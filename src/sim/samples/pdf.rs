//! 合成的 PDF：四頁講義，標題用沒內嵌的中文字型（測後備字型），內文是 Helvetica、
//! 一塊灰底與兩條線。

use crate::document::pdf::assemble;

const LECTURES: [&str; 4] = ["一", "二", "三", "四"];
const EXERCISES: usize = 11;

/// 字串轉成 PDF 的 UTF-16BE 十六進位字串
fn hex(text: &str) -> String {
    text.encode_utf16().map(|unit| format!("{unit:04X}")).collect::<Vec<_>>().concat()
}

fn page(number: usize, lecture: &str, course: &str) -> String {
    let exercises = (1..=EXERCISES)
        .map(|item| {
            format!("(Exercise {number}.{item}: show that the composition of two linear maps is linear.) Tj T* ")
        })
        .collect::<Vec<_>>()
        .concat();
    [
        format!("BT /F2 26 Tf 60 740 Td <{}> Tj ET", hex(&format!("第{lecture}講　{course}"))),
        format!(
            "BT /F1 13 Tf 60 700 Td 16 TL (Lecture {number}: linear maps and their matrices) Tj T* (A linear map sends sums to sums and scalar multiples to scalar multiples.) Tj T* (Every linear map between finite dimensional spaces has a matrix.) Tj ET"
        ),
        "0.85 g 60 420 480 220 re f 0 G 2 w 60 420 480 220 re S".to_owned(),
        "0 g 1.5 w 100 460 m 500 600 l S 100 600 m 500 460 l S".to_owned(),
        format!("BT /F1 11 Tf 60 380 Td 14 TL {exercises}ET"),
    ]
    .join("\n")
}

#[must_use]
pub fn lectures(course: &str) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        String::new(),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
        "<< /Type /Font /Subtype /Type0 /BaseFont /SampleMing /Encoding /UniCNS-UCS2-H /DescendantFonts [5 0 R] >>".to_owned(),
        "<< /Type /Font /Subtype /CIDFontType0 /BaseFont /SampleMing /CIDSystemInfo << /Registry (Adobe) /Ordering (CNS1) /Supplement 0 >> /FontDescriptor 6 0 R /DW 1000 >>".to_owned(),
        "<< /Type /FontDescriptor /FontName /SampleMing /Flags 4 /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 880 /Descent -120 /CapHeight 700 /StemV 80 >>".to_owned(),
    ];
    let mut kids = Vec::new();
    for (index, lecture) in LECTURES.iter().enumerate() {
        let content = page(index + 1, lecture, course);
        let page_object = objects.len() + 1;
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
            page_object + 1
        ));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
        kids.push(format!("{page_object} 0 R"));
    }
    if let Some(pages) = objects.get_mut(1) {
        *pages = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), kids.len());
    }
    // 大綱：每講一項，標題是 UTF-16 字串
    let root = objects.len() + 1;
    if let Some(catalog) = objects.first_mut() {
        *catalog = format!("<< /Type /Catalog /Pages 2 0 R /Outlines {root} 0 R >>");
    }
    objects.push(format!("<< /Type /Outlines /First {} 0 R /Last {} 0 R >>", root + 1, root + kids.len()));
    for (index, (lecture, kid)) in LECTURES.iter().zip(&kids).enumerate() {
        let item = root + 1 + index;
        let next = if index + 1 < kids.len() { format!("/Next {} 0 R", item + 1) } else { String::new() };
        objects.push(format!(
            "<< /Title <FEFF{}> /Parent {root} 0 R {next} /Dest [{kid} /Fit] >>",
            hex(&format!("第{lecture}講　{course}"))
        ));
    }
    assemble(&objects)
}
