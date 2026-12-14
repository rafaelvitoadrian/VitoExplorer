//! Read-only preview for self-contained MS-NBFX binary XML records.
use quick_xml::{
    Writer,
    events::{BytesEnd, BytesStart, BytesText, Event},
};

type Decode<T> = std::result::Result<T, &'static str>;
const INVALID: &str = "Truncated or invalid binary XML";
const UNSUPPORTED: &str = "Unsupported WCF record (dictionary, array, framing or typed value)";
struct Input<'a>(&'a [u8]);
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
    fn name_or_text(&mut self) -> Decode<&'a str> {
        let mut length = 0usize;
        for shift in (0..=28).step_by(7) {
            let byte = self.byte()?;
            length |= usize::from(byte & 0x7f) << shift;
            if byte < 128 {
                return self.utf8(length);
            }
        }
        Err(INVALID)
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
        let name = self.name_or_text()?;
        let mut chars = name.chars();
        if !chars.next().is_some_and(|c| c.is_alphabetic() || c == '_')
            || !chars.all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            return Err(INVALID);
        }
        Ok(name)
    }
    fn text(&mut self, tag: u8) -> Decode<String> {
        Ok(match tag & !1 {
            0x80 => "0".into(),
            0x82 => "1".into(),
            0x84 => "false".into(),
            0x86 => "true".into(),
            0x88 => (self.byte()? as i8).to_string(),
            0x8a => i16::from_le_bytes(self.integer()?).to_string(),
            0x8c => i32::from_le_bytes(self.integer()?).to_string(),
            0x8e => i64::from_le_bytes(self.integer()?).to_string(),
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
            0xb2 => u64::from_le_bytes(self.integer()?).to_string(),
            0xb4 => match self.byte()? {
                0 => "false".into(),
                1 => "true".into(),
                _ => return Err(INVALID),
            },
            _ => return Err(UNSUPPORTED),
        })
    }
}
pub fn preview(bytes: &[u8]) -> Decode<String> {
    if bytes.len() > 65_536 {
        return Err("Binary XML preview is limited to 64 KiB");
    }
    let mut input = Input(bytes);
    let mut stack: Vec<String> = Vec::new();
    let mut writer = Writer::new(Vec::new());
    let mut root = false;
    while !input.0.is_empty() {
        match input.byte()? {
            tag @ (0x40 | 0x41 | 0x5e..=0x77) => {
                if stack.len() == 64 || stack.is_empty() && root {
                    return Err(INVALID);
                }
                root = true;
                let name = match tag {
                    0x40 => input.name()?.to_owned(),
                    0x41 => format!("{}:{}", input.name()?, input.name()?),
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
                        4 | 5 | 0x26..=0x3f => {
                            let attr = match tag {
                                4 => input.name()?.to_owned(),
                                5 => format!("{}:{}", input.name()?, input.name()?),
                                _ => format!("{}:{}", char::from(b'a' + tag - 0x26), input.name()?),
                            };
                            let kind = input.byte()?;
                            if kind % 2 != 0 {
                                return Err(INVALID);
                            }
                            (attr, input.text(kind)?)
                        }
                        _ => return Err(UNSUPPORTED),
                    };
                    element.push_attribute((attribute.as_str(), value.as_str()));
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
                let value = input.text(tag)?;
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
    fn reads_text_and_escapes_xml_without_executing_types() {
        let fixture = b"\x40\x01x\x04\x01a\x98\x01&\x99\x01<";
        assert_eq!(super::preview(fixture).unwrap(), "<x a=\"&amp;\">&lt;</x>");
        assert!(super::preview(&fixture[..fixture.len() - 1]).is_err());
        assert!(super::preview(&[0x42, 0x00, 0x01]).is_err());
    }
}
