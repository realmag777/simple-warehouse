//! Price labels on A4 sheets: name, flavour/size, PVP and a barcode drawn
//! as bars in the PDF (EAN-13 / EAN-8 / UPC-A for barcodes, Code 128 for
//! the internal code when a product has no barcode). 3 × 8 labels of
//! 70 × 37 mm, the common office label sheet; printing can start at any
//! position, to use a sheet that was partly used.

use crate::pdf::{fit, text_width, write_pages, Page, A4};

const MM: f32 = 72.0 / 25.4;
pub const COLUMNS: usize = 3;
pub const ROWS: usize = 8;
pub const PER_SHEET: usize = COLUMNS * ROWS;
const LABEL_W: f32 = 70.0 * MM;
const LABEL_H: f32 = 37.0 * MM;

/// A barcode as module widths: `true` = bar.
pub type Modules = Vec<bool>;

fn bits(pattern: &str) -> impl Iterator<Item = bool> + '_ {
    pattern.bytes().map(|b| b == b'1')
}

const EAN_L: [&str; 10] = ["0001101", "0011001", "0010011", "0111101", "0100011", "0110001", "0101111", "0111011", "0110111", "0001011"];
const EAN_G: [&str; 10] = ["0100111", "0110011", "0011011", "0100001", "0011101", "0111001", "0000101", "0010001", "0001001", "0010111"];
const EAN_R: [&str; 10] = ["1110010", "1100110", "1101100", "1000010", "1011100", "1001110", "1010000", "1000100", "1001000", "1110100"];
/// Parity of the left half by the first digit (L = false, G = true).
const EAN_PARITY: [&str; 10] = ["LLLLLL", "LLGLGG", "LLGGLG", "LLGGGL", "LGLLGG", "LGGLLG", "LGGGLL", "LGLGLG", "LGLGGL", "LGGLGL"];

/// EAN-13 (or UPC-A, which is EAN-13 with a leading 0) as 95 modules.
pub fn ean13(code: &str) -> Option<Modules> {
    let code = if code.len() == 12 { format!("0{code}") } else { code.to_string() };
    if code.len() != 13 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let d: Vec<usize> = code.bytes().map(|b| (b - b'0') as usize).collect();
    let parity = EAN_PARITY[d[0]].as_bytes();
    let mut out: Modules = bits("101").collect();
    for i in 0..6 {
        let table = if parity[i] == b'G' { &EAN_G } else { &EAN_L };
        out.extend(bits(table[d[1 + i]]));
    }
    out.extend(bits("01010"));
    for i in 0..6 {
        out.extend(bits(EAN_R[d[7 + i]]));
    }
    out.extend(bits("101"));
    Some(out)
}

/// EAN-8 as 67 modules.
pub fn ean8(code: &str) -> Option<Modules> {
    if code.len() != 8 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let d: Vec<usize> = code.bytes().map(|b| (b - b'0') as usize).collect();
    let mut out: Modules = bits("101").collect();
    for digit in &d[..4] {
        out.extend(bits(EAN_L[*digit]));
    }
    out.extend(bits("01010"));
    for digit in &d[4..] {
        out.extend(bits(EAN_R[*digit]));
    }
    out.extend(bits("101"));
    Some(out)
}

/// Bar and space widths of the Code 128 symbols 0 to 106 (106 = stop).
const CODE128: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213",
    "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221", "223211", "221132",
    "221231", "213212", "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211",
    "212123", "212321", "232121", "111323", "131123", "131321", "112313", "132113", "132311", "211313",
    "231113", "231311", "112133", "112331", "132131", "113123", "113321", "133121", "313121", "211331",
    "231131", "213113", "213311", "213131", "311123", "311321", "331121", "312113", "312311", "332111",
    "314111", "221411", "431111", "111224", "111422", "121124", "121421", "141122", "141221", "112214",
    "112412", "122114", "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111",
    "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311", "113141",
    "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];
const START_B: usize = 104;
const STOP: usize = 106;

/// Code 128 (set B: printable ASCII) as modules.
pub fn code128(text: &str) -> Option<Modules> {
    if text.is_empty() || !text.bytes().all(|b| (32..127).contains(&b)) {
        return None;
    }
    let mut symbols = vec![START_B];
    symbols.extend(text.bytes().map(|b| (b - 32) as usize));
    let checksum = symbols.iter().enumerate().map(|(i, s)| if i == 0 { *s } else { s * i }).sum::<usize>() % 103;
    symbols.push(checksum);
    symbols.push(STOP);
    let mut out = Modules::new();
    for symbol in symbols {
        for (i, width) in CODE128[symbol].bytes().enumerate() {
            let bar = i % 2 == 0;
            for _ in 0..(width - b'0') {
                out.push(bar);
            }
        }
    }
    Some(out)
}

/// What one label shows.
pub struct Label {
    pub name: String,
    pub variant: String,
    pub price: String,
    /// The barcode when the product has one, else the internal code.
    pub code: String,
}

/// Draw the bars of `modules` from (x, y) up to `height`, `module` wide.
fn draw_bars(page: &mut Page, modules: &Modules, x: f32, y: f32, module: f32, height: f32) {
    let mut i = 0;
    while i < modules.len() {
        if modules[i] {
            let start = i;
            while i < modules.len() && modules[i] {
                i += 1;
            }
            page.rect(x + start as f32 * module, y, (i - start) as f32 * module, height, 0.0);
        } else {
            i += 1;
        }
    }
}

fn draw_label(page: &mut Page, label: &Label, left: f32, bottom: f32) {
    let pad = 3.0 * MM;
    let inner_w = LABEL_W - pad * 2.0;
    let mut y = bottom + LABEL_H - pad - 9.0;
    page.text(left + pad, y, 9.5, true, 0.0, &fit(&label.name, inner_w, 9.5, true));
    y -= 10.0;
    if !label.variant.is_empty() {
        page.text(left + pad, y, 8.0, false, 0.25, &fit(&label.variant, inner_w, 8.0, false));
    }
    // The price, large, at the right.
    let price_size = 17.0;
    page.text_right(left + LABEL_W - pad, bottom + pad + 14.0, price_size, true, 0.0, &label.price);
    // The barcode at the bottom left, with its digits under it.
    let digits = label.code.len();
    let modules = if label.code.bytes().all(|b| b.is_ascii_digit()) && matches!(digits, 12 | 13) {
        ean13(&label.code)
    } else if label.code.bytes().all(|b| b.is_ascii_digit()) && digits == 8 {
        ean8(&label.code)
    } else {
        code128(&label.code)
    };
    if let Some(modules) = modules {
        let max_w = LABEL_W * 0.58;
        // At least 0.25 mm per module so that a scanner reads it.
        let module = (max_w / (modules.len() as f32 + 18.0)).clamp(0.25 * MM, 0.42 * MM);
        let x = left + pad + 4.0 * module;
        let bar_h = 9.0 * MM;
        draw_bars(page, &modules, x, bottom + pad + 7.0, module, bar_h);
        let shown = &label.code;
        let width = text_width(shown, 6.5, false);
        let center = x + modules.len() as f32 * module / 2.0;
        page.text(center - width / 2.0, bottom + pad, 6.5, false, 0.1, shown);
    }
}

/// The PDF of a set of labels, starting at sheet position `skip` (0-based)
/// so that a partly used sheet can be finished.
pub fn render(labels: &[Label], skip: usize) -> Vec<u8> {
    let (page_w, page_h) = A4;
    let margin_x = (page_w - LABEL_W * COLUMNS as f32) / 2.0;
    let margin_y = (page_h - LABEL_H * ROWS as f32) / 2.0;
    let skip = skip.min(PER_SHEET - 1);
    let mut pages = Vec::new();
    let mut page = Page::new();
    let mut position = skip;
    for label in labels {
        if position == PER_SHEET {
            pages.push(std::mem::replace(&mut page, Page::new()));
            position = 0;
        }
        let column = position % COLUMNS;
        let row = position / COLUMNS;
        let left = margin_x + column as f32 * LABEL_W;
        let bottom = page_h - margin_y - (row + 1) as f32 * LABEL_H;
        draw_label(&mut page, label, left, bottom);
        position += 1;
    }
    pages.push(page);
    write_pages(&pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(modules: &Modules) -> String {
        let mut out = String::new();
        let mut run = 1;
        for i in 1..=modules.len() {
            if i < modules.len() && modules[i] == modules[i - 1] {
                run += 1;
            } else {
                out.push(char::from(b'0' + run as u8));
                run = 1;
            }
        }
        out
    }

    #[test]
    fn ean13_has_95_modules_with_its_guards() {
        let m = ean13("4006381333931").unwrap();
        assert_eq!(m.len(), 95);
        assert_eq!(&m[..3], &[true, false, true]);
        assert_eq!(&m[45..50], &[false, true, false, true, false]);
        assert_eq!(&m[92..], &[true, false, true]);
        // First digit 4 -> parity LGLLGG: the second left digit (0) is G.
        let second: String = m[10..17].iter().map(|b| if *b { '1' } else { '0' }).collect();
        assert_eq!(second, EAN_G[0]);
        assert_eq!(ean13("036000291452").unwrap().len(), 95, "UPC-A");
        assert!(ean13("12345").is_none());
        assert_eq!(ean8("96385074").unwrap().len(), 67);
    }

    #[test]
    fn code128_symbols_are_eleven_modules_and_the_checksum_is_right() {
        assert!(CODE128[..106].iter().all(|p| p.bytes().map(|b| (b - b'0') as u32).sum::<u32>() == 11));
        assert_eq!(CODE128[106].bytes().map(|b| (b - b'0') as u32).sum::<u32>(), 13);
        // "P00042": start B, 6 symbols, checksum, stop = 11 × 8 + 13 modules.
        let m = code128("P00042").unwrap();
        assert_eq!(m.len(), 11 * 8 + 13);
        // Starts with Start B (211214) and ends with the stop pattern.
        assert!(widths(&m).starts_with("211214"));
        assert!(widths(&m).ends_with("2331112"));
        assert!(code128("ñ").is_none());
    }

    #[test]
    fn sheets_hold_24_labels_and_can_start_later() {
        let label = || Label { name: "Whey Isolate".into(), variant: "Chocolate 2 kg".into(), price: "49,90 €".into(), code: "8400000000017".into() };
        let one = String::from_utf8_lossy(&render(&[label()], 0)).into_owned();
        assert!(one.contains("/Count 1 "));
        let labels: Vec<Label> = (0..30).map(|_| label()).collect();
        let pdf = String::from_utf8_lossy(&render(&labels, 0)).into_owned();
        assert!(pdf.contains("/Count 2 "));
        // Starting at position 20 of a used sheet: 4 on the first, 26 on two more.
        let pdf = String::from_utf8_lossy(&render(&labels, 20)).into_owned();
        assert!(pdf.contains("/Count 3 "));
    }
}
