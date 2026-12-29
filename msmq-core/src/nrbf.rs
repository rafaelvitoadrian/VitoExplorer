//! A bounded structural preview of selected NRBF records. No type resolution.
struct Input<'a>(&'a [u8]);
impl Input<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }
    fn int(&mut self) -> Option<i32> {
        Some(i32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    fn text(&mut self) -> Option<String> {
        let mut n = 0usize;
        for shift in (0..=28).step_by(7) {
            let b = self.take(1)?[0];
            if shift == 28 && b > 7 {
                return None;
            }
            n |= usize::from(b & 127) << shift;
            if b < 128 {
                return Some(
                    std::str::from_utf8(self.take(n)?)
                        .ok()?
                        .chars()
                        .take(128)
                        .collect(),
                );
            }
        }
        None
    }
    fn record(&mut self, t: u8) -> Option<String> {
        Some(match t {
            1 => format!(
                "ClassWithId object {} metadata {}",
                self.int()?,
                self.int()?
            ),
            2..=5 => {
                let id = self.int()?;
                let name = self.text()?;
                let count = self.int()?;
                if !(0..=128).contains(&count) {
                    return None;
                }
                let fields = (0..count)
                    .map(|_| self.text())
                    .collect::<Option<Vec<_>>>()?;
                format!("Class {id} {name:?} members {fields:?} (stopped before type data)")
            }
            6 | 12 => format!(
                "{} {} {:?}",
                if t == 6 {
                    "BinaryObjectString"
                } else {
                    "BinaryLibrary"
                },
                self.int()?,
                self.text()?
            ),
            9 => format!("MemberReference {}", self.int()?),
            10 => "ObjectNull".into(),
            11 => "MessageEnd".into(),
            13 => format!("Nulls {}", self.take(1)?[0]),
            14 => format!("Nulls {}", self.int()?),
            15..=17 => format!(
                "Array {} length {} (elements omitted)",
                self.int()?,
                self.int()?
            ),
            _ => return None,
        })
    }
}
pub fn outline(bytes: &[u8]) -> String {
    let mut s = Input(bytes);
    let mut out = String::new();
    for _ in 0..64 {
        let Some(&t) = s.0.first() else {
            out.push_str("\nEnd of available preview");
            return out;
        };
        s.0 = &s.0[1..];
        let offset = bytes.len() - s.0.len() + 16;
        let Some(record) = s.record(t) else {
            out.push_str(&format!(
                "\n{offset:04x}  Record {t} unsupported or incomplete"
            ));
            return out;
        };
        out.push_str(&format!("\n{offset:04x}  {record}"));
        if matches!(t,1..=5|11|15..=17) {
            return out;
        }
    }
    out.push_str("\nRecord limit reached");
    out
}
#[test]
fn structure_never_requires_runtime() {
    let data = [12, 1, 0, 0, 0, 1, b'A', 6, 2, 0, 0, 0, 1, b'B', 11];
    for n in 0..data.len() {
        assert!(!outline(&data[..n]).contains("MessageEnd"))
    }
    assert!(outline(&data).contains("BinaryLibrary"));
    assert!(outline(&data).contains("MessageEnd"));
    assert!(outline(&[10; 1000]).contains("limit"));
    assert!(outline(&[6, 0, 0, 0, 0, 255, 255, 255, 255, 255]).contains("incomplete"));
}
