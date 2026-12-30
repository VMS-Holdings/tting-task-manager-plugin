//! The drawings of the sample, as SVG: a frame with a title block, views with center lines, and dimensions.
use std::fmt::Write;

/// What the title block says.
pub struct Title<'a> {
    pub number: &'a str,
    pub name: &'a str,
    pub rev: &'a str,
    pub day: &'a str,
    /// Words for number, name, version and date in the person's language.
    pub heads: [String; 4],
    pub material: &'a str,
    pub scale: &'a str,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Shape {
    BracketA,
    BracketB,
    HousingA,
    HousingB,
    Plate,
    Drive,
    Frame,
    Cart,
}

struct Pen(String);

fn plain(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Pen {
    fn put(&mut self, svg: std::fmt::Arguments) {
        let _ = self.0.write_fmt(svg);
    }

    fn path(&mut self, d: &str) {
        self.put(format_args!("<path d=\"{d}\"/>"));
    }

    fn thin(&mut self, d: &str) {
        self.put(format_args!("<path class=\"t\" d=\"{d}\"/>"));
    }

    fn center(&mut self, d: &str) {
        self.put(format_args!("<path class=\"c\" d=\"{d}\"/>"));
    }

    fn hidden(&mut self, d: &str) {
        self.put(format_args!("<path class=\"h\" d=\"{d}\"/>"));
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: i32) {
        self.put(format_args!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"{r}\"/>"));
    }

    fn circle(&mut self, x: i32, y: i32, r: i32) {
        self.put(format_args!("<circle cx=\"{x}\" cy=\"{y}\" r=\"{r}\"/>"));
    }

    fn text(&mut self, x: i32, y: i32, size: i32, anchor: &str, text: &str) {
        self.put(format_args!("<text x=\"{x}\" y=\"{y}\" font-size=\"{size}\" text-anchor=\"{anchor}\">{}</text>", plain(text)));
    }

    /// A round hole with its center lines.
    fn hole(&mut self, x: i32, y: i32, r: i32) {
        self.circle(x, y, r);
        let far = r + 7;
        self.center(&format!("M{} {y}H{}M{x} {}V{}", x - far, x + far, y - far, y + far));
    }

    /// A dimension from `a` to `b` along `y`, with lines down to `from`.
    fn across(&mut self, a: i32, b: i32, y: i32, from: i32, text: &str) {
        self.thin(&format!("M{a} {from}V{}M{b} {from}V{}M{a} {y}H{b}", y + (y - from).signum() * 6, y + (y - from).signum() * 6));
        self.put(format_args!("<path class=\"f\" d=\"M{a} {y}l10 -3.5v7zM{b} {y}l-10 -3.5v7z\"/>"));
        self.text((a + b) / 2, y - 6, 15, "middle", text);
    }

    /// The same, upright along `x`.
    fn upright(&mut self, a: i32, b: i32, x: i32, from: i32, text: &str) {
        self.thin(&format!("M{from} {a}H{}M{from} {b}H{}M{x} {a}V{b}", x + (x - from).signum() * 6, x + (x - from).signum() * 6));
        self.put(format_args!("<path class=\"f\" d=\"M{x} {a}l-3.5 10h7zM{x} {b}l-3.5 -10h7z\"/>"));
        let y = (a + b) / 2;
        self.put(format_args!("<text transform=\"translate({} {y}) rotate(-90)\" font-size=\"15\" text-anchor=\"middle\">{}</text>", x - 6, plain(text)));
    }

    /// A note on a line that points at something.
    fn note(&mut self, at: (i32, i32), to: (i32, i32), text: &str) {
        let end = if to.0 >= at.0 { to.0 + 14 } else { to.0 - 14 };
        self.thin(&format!("M{} {}L{} {}H{end}", at.0, at.1, to.0, to.1));
        self.put(format_args!("<circle class=\"f\" cx=\"{}\" cy=\"{}\" r=\"3\"/>", at.0, at.1));
        let (x, anchor) = if to.0 >= at.0 { (end + 4, "start") } else { (end - 4, "end") };
        self.text(x, to.1 + 5, 15, anchor, text);
    }

    /// A number in a circle, as in the list of parts.
    fn balloon(&mut self, n: i32, at: (i32, i32), to: (i32, i32)) {
        self.thin(&format!("M{} {}L{} {}", at.0, at.1, to.0, to.1));
        self.put(format_args!("<circle class=\"w\" cx=\"{}\" cy=\"{}\" r=\"15\"/>", to.0, to.1));
        self.text(to.0, to.1 + 5, 15, "middle", &n.to_string());
    }

    /// A triangle with the version beside what it changed.
    fn revised(&mut self, x: i32, y: i32, rev: &str) {
        self.thin(&format!("M{x} {y}l14 24h-28z"));
        self.text(x, y + 20, 13, "middle", rev);
    }
}

fn bracket(p: &mut Pen, moved: bool) {
    p.path("M150 470V150a30 30 0 0 1 30 -30H470V190H240V470Z");
    p.path("M150 470H560V400H240");
    p.thin("M240 200a10 10 0 0 1 10 -10");
    let (left, right) = if moved { (330, 530) } else { (346, 498) };
    for x in [left, right] {
        p.hole(x, 435, 13);
    }
    if moved {
        p.hole(430, 435, 13);
        p.revised(500, 318, "B");
    }
    for y in if moved { vec![220, 300, 380] } else { vec![236, 364] } {
        p.hole(195, y, 13);
    }
    p.across(150, 560, 540, 470, "102.5");
    p.across(left, right, 505, 448, if moved { "50" } else { "38" });
    p.upright(120, 470, 90, 150, "87.5");
    let (top, bottom) = if moved { (220, 380) } else { (236, 364) };
    p.upright(top, bottom, 285, 208, if moved { "40" } else { "32" });
    p.note((left + 9, 426), (400, 330), if moved { "6 x Ø6.6" } else { "4 x Ø6.6" });
    p.rect(690, 120, 34, 350, 4);
    p.path("M724 400H860V470H724");
    p.hidden("M690 213H724M690 227H724M790 400V470M804 400V470");
    p.across(690, 724, 90, 120, "8");
    p.across(690, 860, 540, 470, "42");
}

fn housing(p: &mut Pen, wide: bool) {
    let (cx, cy) = (320, 300);
    p.circle(cx, cy, 185);
    p.circle(cx, cy, 120);
    let bore = if wide { 92 } else { 72 };
    p.circle(cx, cy, bore);
    p.circle(cx, cy, 46);
    p.center(&format!("M{} {cy}H{}M{cx} {}V{}", cx - 215, cx + 215, cy - 215, cy + 215));
    p.put(format_args!("<circle class=\"c\" cx=\"{cx}\" cy=\"{cy}\" r=\"152\"/>"));
    for (x, y) in [(107, 107), (-107, 107), (107, -107), (-107, -107)] {
        p.hole(cx + x, cy + y, 14);
    }
    p.note((cx + 117, cy - 117), (500, 120), "4 x Ø6.6");
    p.across(cx - 185, cx + 185, 540, cy, "Ø62");
    p.note((cx - bore * 7 / 10, cy + bore * 7 / 10), (150, 510), if wide { "Ø30 H7" } else { "Ø28 H7" });
    p.path("M680 115H730V180H820V420H730V485H680Z");
    p.hidden(&format!("M680 254H820M680 346H820M760 {}H820M760 {}H820M760 {}V{}", cy - bore, cy + bore, cy - bore, cy + bore));
    p.center("M655 300H850");
    p.thin("M684 180l40 -40M684 220l46 -46M684 250l60 -60M740 220l36 -36M684 420l46 -46M684 460l46 -46M730 400l40 -40");
    p.upright(cy - bore, cy + bore, 880, 820, if wide { "Ø30" } else { "Ø28" });
    p.across(680, 820, 540, 485, "24");
    p.across(760, 820, 90, 180, if wide { "11" } else { "9" });
    if wide {
        p.revised(925, 280, "B");
    }
}

fn plate(p: &mut Pen) {
    p.path("M120 460L180 150Q186 120 216 120H700Q730 120 738 150L820 460Q824 490 794 490H146Q116 490 120 460Z");
    p.path("M260 200H400L370 400H225Z");
    p.path("M470 200H650L700 400H440Z");
    for (x, y) in [(215, 160), (435, 160), (700, 160), (165, 450), (410, 450), (775, 450)] {
        p.hole(x, y, 12);
    }
    p.across(120, 820, 550, 480, "420");
    p.upright(120, 490, 80, 150, "148");
    p.across(215, 700, 80, 148, "291");
    p.note((709, 152), (800, 110), "6 x Ø8.5");
    p.rect(900, 120, 16, 370, 2);
    p.across(900, 916, 80, 120, "t4");
}

fn drive(p: &mut Pen) {
    p.rect(150, 230, 640, 60, 6);
    for x in [220, 640] {
        p.path(&format!("M{x} 290V420H{}V290", x + 84));
        p.hole(x + 20, 310, 7);
        p.hole(x + 64, 310, 7);
        p.circle(x + 42, 400, 92);
        p.circle(x + 42, 400, 62);
        p.hole(x + 42, 400, 24);
    }
    p.path("M304 388H640M304 412H640");
    p.center("M150 400H800");
    p.rect(400, 170, 150, 60, 8);
    p.thin("M415 185H535M415 200H535M415 215H500");
    p.across(262, 682, 545, 492, "360");
    p.upright(230, 492, 850, 790, "134");
    p.balloon(1, (230, 340), (130, 380));
    p.balloon(2, (262, 400), (130, 460));
    p.balloon(3, (740, 440), (820, 540));
    p.balloon(4, (475, 180), (475, 110));
    p.balloon(5, (660, 310), (620, 160));
    p.balloon(6, (704, 310), (720, 160));
}

fn frame(p: &mut Pen) {
    p.path("M160 470L300 130H316L176 470ZM316 146H760V130H300M760 130V470H744V146");
    p.path("M150 470H800V486H150Z");
    p.path("M250 290H744V306H243M420 146V290M436 146V290M600 306V470M616 306V470");
    for (x, y) in [(308, 138), (752, 138), (246, 298), (752, 298), (428, 298), (608, 298), (168, 478), (752, 478)] {
        p.circle(x, y, 13);
    }
    p.thin("M436 306L600 462M452 306L600 446");
    p.across(150, 800, 550, 486, "620");
    p.upright(130, 486, 860, 768, "410");
    p.balloon(1, (680, 220), (900, 180));
    p.balloon(2, (520, 138), (520, 80));
    p.note((510, 376), (380, 420), "Ø30");
}

fn cart(p: &mut Pen) {
    p.path("M150 90H230L330 420H760V444H314L214 114H150Z");
    p.rect(390, 260, 330, 130, 8);
    p.rect(420, 390, 270, 30, 0);
    p.path("M430 260V230H680V260M470 230V215H640V230");
    for x in [400, 700] {
        p.circle(x, 490, 52);
        p.circle(x, 490, 34);
        p.hole(x, 490, 12);
    }
    p.center("M330 490H780");
    p.thin("M340 542H790");
    p.across(150, 760, 62, 90, "840");
    p.upright(90, 542, 110, 150, "960");
    p.across(400, 700, 580, 542, "410");
    p.balloon(1, (700, 470), (850, 500));
    p.balloon(2, (280, 280), (220, 330));
    p.balloon(3, (560, 320), (850, 320));
}

pub fn svg(shape: Shape, t: &Title) -> String {
    let mut p = Pen(String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 1000 700\" fill=\"none\" stroke=\"#17212b\" stroke-width=\"2.4\" stroke-linejoin=\"round\" font-family=\"Helvetica, Arial, sans-serif\">\
         <style>text{fill:#17212b;stroke:none}.t{stroke-width:1}.c{stroke:#b4402f;stroke-width:1;stroke-dasharray:14 4 3 4}.h{stroke-width:1.3;stroke-dasharray:7 5}.f{fill:#17212b;stroke:none}.w{fill:#fff;stroke-width:1.4}</style>\
         <rect width=\"1000\" height=\"700\" fill=\"#fff\" stroke=\"none\"/>",
    ));
    p.rect(20, 20, 960, 660, 0);
    match shape {
        Shape::BracketA => bracket(&mut p, false),
        Shape::BracketB => bracket(&mut p, true),
        Shape::HousingA => housing(&mut p, false),
        Shape::HousingB => housing(&mut p, true),
        Shape::Plate => plate(&mut p),
        Shape::Drive => drive(&mut p),
        Shape::Frame => frame(&mut p),
        Shape::Cart => cart(&mut p),
    }
    title(&mut p, t);
    p.0 + "</svg>"
}

fn title(p: &mut Pen, t: &Title) {
    p.put(format_args!("<rect x=\"520\" y=\"600\" width=\"460\" height=\"80\" fill=\"#fff\"/>"));
    p.thin("M520 640H880M690 600V640M640 640V680M760 640V680M880 600V680");
    let rev = if t.rev.is_empty() { "-" } else { t.rev };
    let cells = [
        (528, 614, t.heads[0].as_str(), t.number),
        (698, 614, &t.heads[1], t.name),
        (528, 654, "SCALE", t.scale),
        (648, 654, &t.heads[3], t.day),
        (768, 654, "MATERIAL", t.material),
        (888, 614, &t.heads[2], ""),
    ];
    for (x, y, head, value) in cells {
        p.text(x, y, 10, "start", head);
        p.text(x, y + 19, 15, "start", value);
    }
    p.text(930, 662, 40, "middle", rev);
}

/// The picture of the product.
pub fn photo() -> String {
    "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 320 260\"><rect width=\"320\" height=\"260\" fill=\"#e8f1f0\"/>\
     <ellipse cx=\"172\" cy=\"228\" rx=\"118\" ry=\"9\" fill=\"#c5d6d4\"/>\
     <path d=\"M44 42H82L124 176H262\" fill=\"none\" stroke=\"#2f4a4c\" stroke-width=\"11\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\
     <path d=\"M34 42H64\" stroke=\"#e08a3c\" stroke-width=\"15\" stroke-linecap=\"round\"/>\
     <rect x=\"128\" y=\"166\" width=\"140\" height=\"22\" rx=\"6\" fill=\"#3d6b6e\"/><rect x=\"150\" y=\"176\" width=\"70\" height=\"18\" rx=\"4\" fill=\"#e08a3c\"/>\
     <rect x=\"136\" y=\"96\" width=\"74\" height=\"70\" rx=\"4\" fill=\"#d9a566\"/><path d=\"M166 96h14v24h-14z\" fill=\"#f2d8b4\"/>\
     <rect x=\"214\" y=\"120\" width=\"48\" height=\"46\" rx=\"4\" fill=\"#c98f4e\"/>\
     <g fill=\"#263238\"><circle cx=\"150\" cy=\"206\" r=\"22\"/><circle cx=\"244\" cy=\"206\" r=\"22\"/></g>\
     <g fill=\"#9fb8b8\"><circle cx=\"150\" cy=\"206\" r=\"11\"/><circle cx=\"244\" cy=\"206\" r=\"11\"/></g></svg>"
        .into()
}
