//! Uniform Resources, as much as a signing device's QR codes need: a
//! payload as the pure parts of a multi-part UR, and those parts back to
//! the payload. The fountain-coded parts that follow the pure ones in an
//! animation are ignored. From Blockchain Commons' BCR-2020-005 (UR),
//! BCR-2020-012 (Bytewords, the minimal style) and BCR-2024-001
//! (multipart UR); the payload is one CBOR byte string, as `crypto-psbt`
//! is in BCR-2020-006.

/// The first and last letter of each of the 256 Bytewords.
const MINIMAL: &[u8; 512] = b"\
aeadaoaxaaahamatayasbkbdbnbtbabsbebybgbwbbbzcmchcscfcycwcecackct\
cxclcpcndkdadsdidedtdrdndwdpdmdldyeheyeoeeecenemetesftfrfnfsfmfh\
fzfpfwfxfyfefgflfdgagegrgsgtglgwgdgygmgughgohfhghdhkhthphhhlhyhe\
hnhsidiaieihiyioisinimjejzjnjtjljojsjpjkjykpkoktkskkknkgkekikblb\
lalylflslrlplnltloldlelulklgmnmymhmemomumwmdmtmsmknlnyndnsntnnne\
nboyoeotoxonolospdptpkpypspmplpepfpaprqdqzrerprlrorhrdrkrfryrnrs\
rtsesasrssskswstspsosgsbsfsntotktitttdtetytltbtstptatnuyuoutueur\
vtvyvovlvevwvavdvswlwdwmwpwewywswtwnwzwfwkykynylyaytzszoztzczezm";

/// CRC-32 (ISO 3309), bitwise.
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |c, _| {
            c >> 1 ^ (0xedb8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// A CBOR head: the major type with its argument (RFC 8949 §3).
fn head(major: u8, value: u64, out: &mut Vec<u8>) {
    let bytes = value.to_be_bytes();
    match value {
        0..24 => out.push(major << 5 | value as u8),
        24..0x100 => out.extend([major << 5 | 24, bytes[7]]),
        0x100..0x1_0000 => {
            out.push(major << 5 | 25);
            out.extend(&bytes[6..]);
        }
        _ => {
            out.push(major << 5 | 26);
            out.extend(&bytes[4..]);
        }
    }
}

/// Reads a head of the given major type from the front of `data`.
fn take(major: u8, data: &mut &[u8]) -> Option<u64> {
    let (&first, rest) = data.split_first()?;
    if first >> 5 != major {
        return None;
    }
    let width = match first & 31 {
        n @ 0..24 => {
            *data = rest;
            return Some(u64::from(n));
        }
        24 => 1,
        25 => 2,
        26 => 4,
        _ => return None,
    };
    let (argument, rest) = rest.split_at_checked(width)?;
    *data = rest;
    Some(argument.iter().fold(0, |acc, &b| acc << 8 | u64::from(b)))
}

/// `payload` as the texts of a multi-part UR of type `kind`, each part
/// carrying at most `fragment` bytes.
pub(crate) fn parts(kind: &str, payload: &[u8], fragment: usize) -> Vec<String> {
    let mut message = Vec::new();
    head(2, payload.len() as u64, &mut message);
    message.extend(payload);
    let count = message.len().div_ceil(fragment);
    let size = message.len().div_ceil(count);
    let checksum = crc32(&message);
    let mut padded = message.clone();
    padded.resize(size * count, 0);
    padded
        .chunks(size)
        .enumerate()
        .map(|(i, chunk)| {
            let mut body = vec![0x85];
            head(0, i as u64 + 1, &mut body);
            head(0, count as u64, &mut body);
            head(0, message.len() as u64, &mut body);
            head(0, u64::from(checksum), &mut body);
            head(2, size as u64, &mut body);
            body.extend(chunk);
            let sum = crc32(&body);
            body.extend(sum.to_be_bytes());
            let words: String = body
                .iter()
                .flat_map(|&b| MINIMAL[2 * b as usize..][..2].iter().map(|&c| c as char))
                .collect();
            format!("ur:{kind}/{}-{count}/{words}", i + 1).to_ascii_uppercase()
        })
        .collect()
}

/// The payload of a multi-part UR of type `kind`, once `texts` hold all
/// of its pure parts.
pub(crate) fn join<'a>(kind: &str, texts: impl IntoIterator<Item = &'a str>) -> Option<Vec<u8>> {
    let mut fragments: Vec<Option<Vec<u8>>> = Vec::new();
    let mut expected = None;
    for text in texts {
        let text = text.to_ascii_lowercase();
        let Some(rest) = text.strip_prefix(&format!("ur:{kind}/")) else {
            continue;
        };
        let (_, words) = rest.split_once('/')?;
        let body: Vec<u8> = words
            .as_bytes()
            .chunks(2)
            .map(|pair| MINIMAL.chunks(2).position(|w| w == pair).map(|b| b as u8))
            .collect::<Option<_>>()?;
        let (body, sum) = body.split_at_checked(body.len().checked_sub(4)?)?;
        if crc32(body).to_be_bytes() != sum {
            return None;
        }
        let mut body = body.strip_prefix(&[0x85])?;
        let sequence = take(0, &mut body)? as usize;
        let count = take(0, &mut body)? as usize;
        let length = take(0, &mut body)? as usize;
        let checksum = take(0, &mut body)? as u32;
        if take(2, &mut body)? as usize != body.len() {
            return None;
        }
        fragments.resize(count, None);
        if (1..=count).contains(&sequence) {
            fragments[sequence - 1] = Some(body.to_vec());
        }
        expected = Some((length, checksum));
    }
    let (length, checksum) = expected?;
    let mut message = fragments.into_iter().collect::<Option<Vec<_>>>()?.concat();
    message.truncate(length);
    if crc32(&message) != checksum {
        return None;
    }
    let mut payload = &message[..];
    (take(2, &mut payload)? as usize == payload.len()).then(|| payload.to_vec())
}
