//! Draws lines of input as SVG: `draw name x y scale ratio "f(x) = …" …`; scale 0 fits,
//! ratio 0 draws in space.
use geopen_core::{doc::Doc, draw::*, view::*, view2::View2, view3::View3};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a[i].parse::<f64>().unwrap();
    let mut d = Doc::new();
    for l in &a[5..] {
        if let Err(e) = d.define_with_sliders(l, None) {
            println!("{l}: {} {}", e.key, e.detail);
        }
    }
    let mut v = View2 { x: n(1), y: n(2), scale: n(3), ratio: n(4), w: 640.0, h: 480.0, frame: None };
    if n(3) == 0.0 {
        v.fit(&d, [0.0; 3]);
        println!("{} {} {} {}", v.x, v.y, v.scale, v.ratio);
    }
    let set = Settings::default();
    let mut out = DrawList::default();
    let t = std::time::Instant::now();
    let sc = Scene { doc: &d, set: &set, theme: LIGHT, selected: &[], hover: None, traces: &[] };
    if n(4) == 0.0 {
        let mut v = View3::default();
        v.resize(640.0, 480.0);
        v.scale = n(3);
        v.render(&sc, &mut out);
    } else {
        v.render(&sc, &mut out);
    }
    println!("{} {:?} ops {}", a[0], t.elapsed(), out.ops.len());
    std::fs::write(&a[0], out.to_svg(640.0, 480.0, &LIGHT)).unwrap();
}
