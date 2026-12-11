use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Eol {
    Lf,
    Crlf,
    Cr,
    Mixed,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Utf8Bom,
    Utf16Le,
    Utf16Be,
    Ansi,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileMeta {
    pub eol: Eol,
    pub encoding: Encoding,
    pub mtime: Option<u64>,
}

pub struct Captured {
    pub stored: String,
    pub meta: FileMeta,
}

impl FileMeta {
    pub fn info_string(&self) -> String {
        let mut info = format!("eol={} encoding={}", self.eol.as_str(), self.encoding.as_str());
        if let Some(mtime) = self.mtime {
            info.push_str(&format!(" mtime={mtime}"));
        }
        info
    }

    pub fn parse(info: &str) -> Self {
        let mut eol = Eol::Lf;
        let mut encoding = Encoding::Utf8;
        let mut mtime = None;
        for part in info.split_whitespace() {
            if let Some(value) = part.strip_prefix("eol=") {
                eol = Eol::parse(value);
            } else if let Some(value) = part.strip_prefix("encoding=") {
                encoding = Encoding::parse(value);
            } else if let Some(value) = part.strip_prefix("mtime=") {
                mtime = value.parse().ok();
            }
        }
        Self { eol, encoding, mtime }
    }

    pub fn to_bytes(&self, stored: &str) -> Vec<u8> {
        let text = if self.eol == Eol::Cr {
            stored.replace('\n', "\r")
        } else {
            stored.to_string()
        };
        match self.encoding {
            Encoding::Utf8 => text.into_bytes(),
            Encoding::Utf8Bom => {
                let mut bytes = vec![0xEF, 0xBB, 0xBF];
                bytes.extend(text.into_bytes());
                bytes
            }
            Encoding::Utf16Le => encode_utf16(UTF_16LE, &text, &[0xFF, 0xFE]),
            Encoding::Utf16Be => encode_utf16(UTF_16BE, &text, &[0xFE, 0xFF]),
            Encoding::Ansi => {
                let (encoded, _, _) = WINDOWS_1252.encode(&text);
                encoded.into_owned()
            }
        }
    }
}

impl Eol {
    fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "lf",
            Self::Crlf => "crlf",
            Self::Cr => "cr",
            Self::Mixed => "mixed",
            Self::None => "none",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "crlf" => Self::Crlf,
            "cr" => Self::Cr,
            "mixed" => Self::Mixed,
            "none" => Self::None,
            _ => Self::Lf,
        }
    }
}

impl Encoding {
    fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf8Bom => "utf-8-bom",
            Self::Utf16Le => "utf-16le",
            Self::Utf16Be => "utf-16be",
            Self::Ansi => "ansi",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "utf-8-bom" => Self::Utf8Bom,
            "utf-16le" => Self::Utf16Le,
            "utf-16be" => Self::Utf16Be,
            "ansi" => Self::Ansi,
            _ => Self::Utf8,
        }
    }
}

pub fn capture(bytes: &[u8], mtime: Option<u64>) -> Option<Captured> {
    let (encoding, text) = decode(bytes)?;
    let eol = detect_eol(&text);
    let stored = if eol == Eol::Cr {
        text.replace('\r', "\n")
    } else {
        text
    };
    Some(Captured {
        stored,
        meta: FileMeta { eol, encoding, mtime },
    })
}

fn decode(bytes: &[u8]) -> Option<(Encoding, String)> {
    if bytes.starts_with(&[0xFF, 0xFE, 0x00, 0x00]) || bytes.starts_with(&[0x00, 0x00, 0xFE, 0xFF]) {
        return None;
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (text, _, _) = UTF_16LE.decode(&bytes[2..]);
        return Some((Encoding::Utf16Le, text.into_owned()));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (text, _, _) = UTF_16BE.decode(&bytes[2..]);
        return Some((Encoding::Utf16Be, text.into_owned()));
    }
    if has_nul_in_prefix(bytes) {
        return None;
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return Some((Encoding::Utf8Bom, lossy_utf8(rest)));
    }
    if let Ok(text) = String::from_utf8(bytes.to_vec()) {
        return Some((Encoding::Utf8, text));
    }
    let (text, _, _) = WINDOWS_1252.decode(bytes);
    Some((Encoding::Ansi, text.into_owned()))
}

fn lossy_utf8(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned())
}

fn has_nul_in_prefix(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|byte| *byte == 0)
}

fn detect_eol(text: &str) -> Eol {
    let crlf = text.matches("\r\n").count();
    let bare = text.replace("\r\n", "");
    let lf = bare.matches('\n').count();
    let cr = bare.matches('\r').count();
    match (crlf > 0, lf > 0, cr > 0) {
        (false, false, false) => Eol::None,
        (true, false, false) => Eol::Crlf,
        (false, true, false) => Eol::Lf,
        (false, false, true) => Eol::Cr,
        _ => Eol::Mixed,
    }
}

fn encode_utf16(encoding: &'static encoding_rs::Encoding, text: &str, bom: &[u8]) -> Vec<u8> {
    let (encoded, _, _) = encoding.encode(text);
    let mut bytes = bom.to_vec();
    bytes.extend(encoded.iter().copied());
    bytes
}

pub fn opening_fence(fence: &str, meta: &FileMeta) -> String {
    format!("{fence} {}", meta.info_string())
}

pub fn split_opening_fence(line: &str) -> Option<(String, String)> {
    let ticks = line.chars().take_while(|ch| *ch == '`').count();
    if ticks < 3 {
        return None;
    }
    let fence = "`".repeat(ticks);
    let info = line[fence.len()..].trim().to_string();
    Some((fence, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_crlf_roundtrips_bytes() {
        let original = b"caf\xe9\r\n".to_vec();
        let captured = capture(&original, Some(1_700_000_000)).unwrap();
        assert_eq!(captured.meta.encoding, Encoding::Ansi);
        assert_eq!(captured.meta.eol, Eol::Crlf);
        assert!(captured.meta.info_string().contains("encoding=ansi"));
        assert_eq!(captured.meta.to_bytes(&captured.stored), original);
    }

    #[test]
    fn utf8_bom_and_plain_utf8_stay_distinct() {
        let bom = b"\xEF\xBB\xBFoi\n".to_vec();
        let plain = b"oi\n".to_vec();
        let with_bom = capture(&bom, None).unwrap();
        let without = capture(&plain, None).unwrap();
        assert_eq!(with_bom.meta.encoding, Encoding::Utf8Bom);
        assert_eq!(without.meta.encoding, Encoding::Utf8);
        assert_eq!(with_bom.meta.to_bytes(&with_bom.stored), bom);
        assert_eq!(without.meta.to_bytes(&without.stored), plain);
    }
}
