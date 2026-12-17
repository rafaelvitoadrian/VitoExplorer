//! Bounded read-only preview for MS-NBFX and WCF binary envelopes.
use quick_xml::{
    Writer,
    events::{BytesEnd, BytesStart, BytesText, Event},
};

type Decode<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "Truncated or invalid binary XML";
const UNSUPPORTED: &str = "Unsupported WCF framing or binary XML record";
struct Input<'a>(&'a [u8]);
const LIMIT: usize = 65_536;
impl<'a> Input<'a> {
    fn take(&mut self, len: usize) -> Decode<&'a [u8]> {
        let (data, rest) = self.0.split_at_checked(len).ok_or(INVALID)?;
        self.0 = rest;
        Ok(data)
    }
    fn byte(&mut self) -> Decode<u8> {
        Ok(self.take(1)?[0])
    }
    fn integer<const N: usize>(&mut self) -> Decode<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| INVALID)
    }
    fn varint(&mut self) -> Decode<usize> {
        let mut length = 0usize;
        for shift in (0..=28).step_by(7) {
            let byte = self.byte()?;
            if shift == 28 && byte > 7 {
                return Err(INVALID);
            }
            length |= usize::from(byte & 0x7f) << shift;
            if byte < 128 {
                return Ok(length);
            }
        }
        Err(INVALID)
    }
    fn name_or_text(&mut self) -> Decode<&'a str> {
        let size = self.varint()?;
        self.utf8(size)
    }
    fn dictionary(&mut self, session: &[&'a str]) -> Decode<&'a str> {
        let key = self.varint()?;
        if key % 2 == 0 {
            crate::wcf_dictionary::STRINGS
                .get(key / 2)
                .copied()
                .ok_or("Unknown WCF static dictionary key")
        } else {
            session
                .get(key / 2)
                .copied()
                .ok_or("WCF session dictionary record unavailable")
        }
    }
    fn utf8(&mut self, len: usize) -> Decode<&'a str> {
        let text = std::str::from_utf8(self.take(len)?).map_err(|_| INVALID)?;
        if text
            .chars()
            .any(|c| c < ' ' && !matches!(c, '\t' | '\r' | '\n'))
        {
            return Err(INVALID);
        }
        Ok(text)
    }
    fn name(&mut self) -> Decode<&'a str> {
        validate_name(self.name_or_text()?)
    }
}
fn validate_name(name: &str) -> Decode<&str> {
    let mut chars = name.chars();
    if !chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
        || !chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(INVALID);
    }
    Ok(name)
}
impl<'a> Input<'a> {
    fn unicode(&mut self, len: usize) -> Decode<String> {
        if !len.is_multiple_of(2) {
            return Err(INVALID);
        }
        let bytes = self.take(len)?;
        let words = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(u16::from_le_bytes);
        char::decode_utf16(words)
            .map(|c| {
                let c = c.map_err(|_| INVALID)?;
                if c < ' ' && !matches!(c, '\t' | '\r' | '\n') {
                    return Err(INVALID);
                }
                Ok(c)
            })
            .collect()
    }
    fn text(&mut self, tag: u8, session: &[&'a str]) -> Decode<String> {
        Ok(match tag & !1 {
            0x80 => "0".into(),
            0x82 => "1".into(),
            0x84 => "false".into(),
            0x86 => "true".into(),
            0x88 => (self.byte()? as i8).to_string(),
            0x8a => i16::from_le_bytes(self.integer()?).to_string(),
            0x8c => i32::from_le_bytes(self.integer()?).to_string(),
            0x8e => i64::from_le_bytes(self.integer()?).to_string(),
            0x90 => float_text(f64::from(f32::from_le_bytes(self.integer()?))),
            0x92 => float_text(f64::from_le_bytes(self.integer()?)),
            0xac | 0xb0 => {
                let a = u32::from_le_bytes(self.integer()?);
                let b = u16::from_le_bytes(self.integer()?);
                let c = u16::from_le_bytes(self.integer()?);
                let d = self.integer::<8>()?;
                let prefix = if tag & !1 == 0xac { "urn:uuid:" } else { "" };
                format!(
                    "{prefix}{a:08x}-{b:04x}-{c:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
                    d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
                )
            }
            0xbc => {
                let prefix = self.byte()?;
                if prefix >= 26 {
                    return Err(INVALID);
                }
                format!(
                    "{}:{}",
                    char::from(b'a' + prefix),
                    validate_name(self.dictionary(session)?)?
                )
            }
            0x98 => {
                let n = usize::from(self.byte()?);
                self.utf8(n)?.into()
            }
            0x9a => {
                let n = usize::from(u16::from_le_bytes(self.integer()?));
                self.utf8(n)?.into()
            }
            0x9c => {
                let n = u32::from_le_bytes(self.integer()?) as usize;
                self.utf8(n)?.into()
            }
            0xa8 => String::new(),
            0xaa => self.dictionary(session)?.into(),
            0xb2 => u64::from_le_bytes(self.integer()?).to_string(),
            0xb4 => match self.byte()? {
                0 => "false".into(),
                1 => "true".into(),
                _ => return Err(INVALID),
            },
            0xb6 => {
                let n = usize::from(self.byte()?);
                self.unicode(n)?
            }
            0xb8 => {
                let n = usize::from(u16::from_le_bytes(self.integer()?));
                self.unicode(n)?
            }
            0xba => {
                let n = u32::from_le_bytes(self.integer()?) as usize;
                self.unicode(n)?
            }
            _ => return Err(UNSUPPORTED),
        })
    }
}
fn float_text(value: f64) -> String {
    match value {
        f64::INFINITY => "INF".into(),
        f64::NEG_INFINITY => "-INF".into(),
        _ => value.to_string(),
    }
}
pub fn preview(bytes: &[u8]) -> Decode<String> {
    if bytes.len() > LIMIT {
        return Err("Binary XML preview is limited to 64 KiB");
    }
    if matches!(bytes.first(), Some(0 | 5 | 6)) {
        let (envelope, session) = envelope(bytes)?;
        return if session {
            decode_session(&envelope)
        } else {
            decode(&envelope, &[])
        };
    }
    decode(bytes, &[]).or_else(|error| {
        if bytes.first().is_some_and(|tag| matches!(*tag, 0x40..=0x77)) {
            Err(error)
        } else {
            decode_session(bytes).map_err(|_| error)
        }
    })
}
fn decode_session(bytes: &[u8]) -> Decode<String> {
    let mut input = Input(bytes);
    let size = input.varint()?;
    let mut table = Input(input.take(size)?);
    let mut session = Vec::new();
    while !table.0.is_empty() {
        if session.len() >= 4096 {
            return Err("WCF session dictionary exceeds preview limit");
        }
        session.push(table.name_or_text()?);
    }
    decode(input.0, &session)
}
fn envelope(bytes: &[u8]) -> Decode<(Vec<u8>, bool)> {
    let mut input = Input(bytes);
    let mut session = false;
    if bytes.first() == Some(&0) {
        if input.take(4)? != [0, 1, 0, 1] || !matches!(input.byte()?, 1..=4) || input.byte()? != 2 {
            return Err(UNSUPPORTED);
        }
        input.name_or_text()?;
        if input.byte()? != 3 {
            return Err(UNSUPPORTED);
        }
        session = match input.byte()? {
            7 => false,
            8 => true,
            _ => return Err(UNSUPPORTED),
        };
        if input.byte()? != 12 {
            return Err(UNSUPPORTED);
        }
    }
    let tag = input.byte()?;
    let mut data = Vec::new();
    loop {
        let size = input.varint()?;
        if tag == 5 && size == 0 {
            break;
        }
        if !matches!(tag, 5 | 6) || data.len() + size > LIMIT {
            return Err(INVALID);
        }
        data.extend_from_slice(input.take(size)?);
        if tag == 6 {
            break;
        }
    }
    if !matches!(input.0, [] | [7]) {
        return Err("WCF preview accepts one complete envelope");
    }
    Ok((data, session))
}
fn decode<'a>(bytes: &'a [u8], session: &[&'a str]) -> Decode<String> {
    let mut input = Input(bytes);
    let mut stack: Vec<String> = Vec::new();
    let mut writer = Writer::new(Vec::new());
    let mut root = false;
    while !input.0.is_empty() {
        let record = input.byte()?;
        let array = record == 3;
        let record = if array {
            let element = input.byte()?;
            if stack.is_empty() || !(0x40..=0x77).contains(&element) {
                return Err(INVALID);
            }
            element
        } else {
            record
        };
        match record {
            tag @ 0x40..=0x77 => {
                if stack.len() == 64 || stack.is_empty() && root {
                    return Err(INVALID);
                }
                root = true;
                let name = match tag {
                    0x40 => input.name()?.to_owned(),
                    0x41 => format!("{}:{}", input.name()?, input.name()?),
                    0x42 => validate_name(input.dictionary(session)?)?.into(),
                    0x43 => format!(
                        "{}:{}",
                        input.name()?,
                        validate_name(input.dictionary(session)?)?
                    ),
                    0x44..=0x5d => format!(
                        "{}:{}",
                        char::from(b'a' + tag - 0x44),
                        validate_name(input.dictionary(session)?)?
                    ),
                    _ => format!("{}:{}", char::from(b'a' + tag - 0x5e), input.name()?),
                };
                let mut element = BytesStart::new(name.as_str());
                while let Some(tag @ 4..=0x3f) = input.0.first().copied() {
                    input.byte()?;
                    let (attribute, value) = match tag {
                        8 => ("xmlns".into(), input.name_or_text()?.to_owned()),
                        9 => (
                            format!("xmlns:{}", input.name()?),
                            input.name_or_text()?.to_owned(),
                        ),
                        10 => ("xmlns".into(), input.dictionary(session)?.into()),
                        11 => (
                            format!("xmlns:{}", input.name()?),
                            input.dictionary(session)?.into(),
                        ),
                        4..=7 | 0x0c..=0x3f => {
                            let attr = match tag {
                                4 => input.name()?.to_owned(),
                                5 => format!("{}:{}", input.name()?, input.name()?),
                                6 => validate_name(input.dictionary(session)?)?.into(),
                                7 => format!(
                                    "{}:{}",
                                    input.name()?,
                                    validate_name(input.dictionary(session)?)?
                                ),
                                0x0c..=0x25 => format!(
                                    "{}:{}",
                                    char::from(b'a' + tag - 0x0c),
                                    validate_name(input.dictionary(session)?)?
                                ),
                                _ => format!("{}:{}", char::from(b'a' + tag - 0x26), input.name()?),
                            };
                            let kind = input.byte()?;
                            if kind % 2 != 0 {
                                return Err(INVALID);
                            }
                            (attr, input.text(kind, session)?)
                        }
                        _ => return Err(UNSUPPORTED),
                    };
                    element.push_attribute((attribute.as_str(), value.as_str()));
                }
                if array {
                    if input.byte()? != 1 {
                        return Err(INVALID);
                    }
                    let kind = input.byte()?;
                    if !matches!(kind, 0x8b | 0x8d | 0x8f | 0x91 | 0x93 | 0xb1 | 0xb5) {
                        return Err(UNSUPPORTED);
                    }
                    let count = input.varint()?;
                    if count == 0 || count > LIMIT {
                        return Err(INVALID);
                    }
                    for _ in 0..count {
                        let value = input.text(kind, session)?;
                        writer
                            .write_event(Event::Start(element.borrow()))
                            .and_then(|_| writer.write_event(Event::Text(BytesText::new(&value))))
                            .and_then(|_| {
                                writer.write_event(Event::End(BytesEnd::new(name.as_str())))
                            })
                            .map_err(|_| INVALID)?;
                        if writer.get_ref().len() > 524_288 {
                            return Err("Expanded XML exceeds preview limit");
                        }
                    }
                    continue;
                }
                writer
                    .write_event(Event::Start(element))
                    .map_err(|_| INVALID)?;
                stack.push(name);
            }
            1 => {
                let name = stack.pop().ok_or(INVALID)?;
                writer
                    .write_event(Event::End(BytesEnd::new(name)))
                    .map_err(|_| INVALID)?;
            }
            tag @ 0x80..=0xbd if !stack.is_empty() => {
                let value = input.text(tag, session)?;
                writer
                    .write_event(Event::Text(BytesText::new(&value)))
                    .map_err(|_| INVALID)?;
                if tag % 2 != 0 {
                    let name = stack.pop().ok_or(INVALID)?;
                    writer
                        .write_event(Event::End(BytesEnd::new(name)))
                        .map_err(|_| INVALID)?;
                }
            }
            _ => return Err(UNSUPPORTED),
        }
        if writer.get_ref().len() > 524_288 {
            return Err("Expanded XML exceeds preview limit");
        }
    }
    if !root || !stack.is_empty() {
        return Err(INVALID);
    }
    String::from_utf8(writer.into_inner()).map_err(|_| INVALID)
}
#[cfg(test)]
mod tests {
    #[test]
    fn resolves_static_and_session_dictionary_and_wcf_framing() {
        let raw = [0x42, 0x02, 0x0a, 0x04, 0x42, 0x0e, 0x99, 1, b'x', 1];
        let expected =
            "<Envelope xmlns=\"http://www.w3.org/2003/05/soap-envelope\"><Body>x</Body></Envelope>";
        assert_eq!(super::preview(&raw).unwrap(), expected);
        let mut frame = vec![0, 1, 0, 1, 4, 2, 1, b'v', 3, 7, 12, 6, raw.len() as u8];
        frame.extend(raw);
        frame.push(7);
        assert_eq!(super::preview(&frame).unwrap(), expected);
        let dynamic = [
            0, 1, 0, 1, 4, 2, 1, b'v', 3, 8, 12, 5, 6, 2, 1, b'X', 0x42, 1, 1, 0, 7,
        ];
        assert_eq!(super::preview(&dynamic).unwrap(), "<X></X>");
        assert!(super::preview(&dynamic[..dynamic.len() - 2]).is_err());
    }
    #[test]
    fn typed_arrays_use_one_template_and_check_each_value() {
        let bytes = [
            0x40, 1, b'r', 3, 0x40, 1, b'n', 1, 0x8b, 2, 42, 0, 0xff, 0xff, 1,
        ];
        assert_eq!(super::preview(&bytes).unwrap(), "<r><n>42</n><n>-1</n></r>");
        assert!(super::preview(&bytes[..12]).is_err());
    }
    #[test]
    fn reads_text_and_escapes_xml_without_executing_types() {
        let fixture = b"\x40\x01x\x04\x01a\x98\x01&\x99\x01<";
        assert_eq!(super::preview(fixture).unwrap(), "<x a=\"&amp;\">&lt;</x>");
        assert!(super::preview(&fixture[..fixture.len() - 1]).is_err());
        assert!(super::preview(&[0x42, 0x01, 0x01]).is_err());
    }
}
