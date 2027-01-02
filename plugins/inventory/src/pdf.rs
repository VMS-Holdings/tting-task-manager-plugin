//! The smallest PDF that holds pictures: A4 upright, one JPEG on each page, kept as it is.
use crate::rpc::{Out, user};

const WIDE: f64 = 595.28;
const HIGH: f64 = 841.89;

/// Width, height and number of colors of a JPEG, from its frame header.
fn frame(jpeg: &[u8]) -> Option<(u32, u32, u8)> {
    if !jpeg.starts_with(&[0xff, 0xd8]) {
        return None;
    }
    let mut i = 2;
    loop {
        while *jpeg.get(i)? == 0xff && *jpeg.get(i + 1)? == 0xff {
            i += 1;
        }
        let (mark, len) = (*jpeg.get(i + 1)?, u16::from_be_bytes([*jpeg.get(i + 2)?, *jpeg.get(i + 3)?]) as usize);
        if jpeg[i] != 0xff || len < 2 {
            return None;
        }
        if matches!(mark, 0xc0..=0xcf) && !matches!(mark, 0xc4 | 0xc8 | 0xcc) {
            let two = |n: usize| Some(u32::from(u16::from_be_bytes([*jpeg.get(n)?, *jpeg.get(n + 1)?])));
            let (h, w) = (two(i + 5)?, two(i + 7)?);
            return (w > 0 && h > 0).then_some((w, h, *jpeg.get(i + 9)?));
        }
        i += 2 + len;
    }
}

pub fn make(pages: &[Vec<u8>]) -> Out<Vec<u8>> {
    let mut out = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut starts = vec![];
    let mut object = |out: &mut Vec<u8>, head: String, data: Option<&[u8]>| {
        starts.push(out.len());
        out.extend(format!("{} 0 obj\n{head}\n", starts.len()).bytes());
        if let Some(d) = data {
            out.extend(b"stream\n");
            out.extend(d);
            out.extend(b"\nendstream\n");
        }
        out.extend(b"endobj\n");
    };
    let kids: Vec<String> = (0..pages.len()).map(|n| format!("{} 0 R", 3 + n * 3)).collect();
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    object(&mut out, format!("<< /Type /Pages /Count {} /Kids [{}] >>", pages.len(), kids.join(" ")), None);
    for (n, jpeg) in pages.iter().enumerate() {
        let (w, h, colors) = frame(jpeg).ok_or_else(|| user("error.failed"))?;
        let space = match colors {
            1 => "/DeviceGray",
            3 => "/DeviceRGB",
            _ => return Err(user("error.failed")),
        };
        let scale = (WIDE / f64::from(w)).min(HIGH / f64::from(h));
        let (sw, sh) = (f64::from(w) * scale, f64::from(h) * scale);
        let draw = format!("q {sw:.2} 0 0 {sh:.2} {:.2} {:.2} cm /P Do Q", (WIDE - sw) / 2.0, HIGH - sh);
        let me = 3 + n * 3;
        object(&mut out, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {WIDE} {HIGH}] /Resources << /XObject << /P {} 0 R >> >> /Contents {} 0 R >>", me + 2, me + 1), None);
        object(&mut out, format!("<< /Length {} >>", draw.len()), Some(draw.as_bytes()));
        let head = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace {space} /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>", jpeg.len());
        object(&mut out, head, Some(jpeg));
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", starts.len() + 1).bytes());
    for s in &starts {
        out.extend(format!("{s:010} 00000 n \n").bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", starts.len() + 1).bytes());
    Ok(out)
}
