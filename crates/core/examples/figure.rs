//! Draws a construction without a browser:
//! `cargo run --example figure -- 3d < commands.txt > figure.svg`
//!
//! Lines are commands. `#color A #ff0000`, `#fill poly 0.5`, `#hide c`, `#label s both`,
//! `#yaw 40`, `#pitch 20`, `#perspective`, `#noaxes`, `#dark` change the look.

use geopen_core::{doc::*, draw::*, view::*, view2::*, view3::*};
use std::io::Read;

fn main() {
    let mut src = String::new();
    std::io::stdin().read_to_string(&mut src).expect("commands on standard input");
    let mode3 = std::env::args().any(|a| a == "3d");
    let (mut doc, mut set, mut theme) = (Doc::new(), Settings::default(), LIGHT);
    let (mut v2, mut v3) = (View2::default(), View3::default());
    let (mut yaw, mut pitch) = (v3.yaw.to_degrees(), v3.pitch.to_degrees());
    for line in src.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(o) = line.strip_prefix('#') {
            let w: Vec<&str> = o.split_whitespace().collect();
            let num = |i: usize| w.get(i).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let id = w.get(1).and_then(|n| doc.find(n));
            match (w[0], id) {
                ("yaw", _) => yaw = num(1),
                ("pitch", _) => pitch = num(1),
                ("perspective", _) => set.perspective = true,
                ("noaxes", _) => (set.axes, set.grid) = ([false; 2], [false; 2]),
                ("dark", _) => theme = DARK,
                ("color", Some(i)) => {
                    let c = u32::from_str_radix(w[2].trim_start_matches('#'), 16).unwrap_or(0);
                    doc.set_style(i, |s| s.color = c);
                }
                ("fill", Some(i)) => doc.set_style(i, |s| s.fill = num(2) as f32),
                ("ticks", Some(i)) => doc.set_style(i, |s| s.ticks = num(2) as u8),
                ("hide", Some(i)) => doc.set_style(i, |s| s.visible = false),
                ("label", Some(i)) => doc.set_style(i, |s| s.label = Label::from_key(w[2]).unwrap_or(Label::Name)),
                _ => eprintln!("unknown option {line}"),
            }
        } else if let Err(e) = doc.define(line) {
            eprintln!("{line}: {} ({})", e.key, e.detail);
        }
    }
    let scene = Scene { doc: &doc, set: &set, theme, selected: &[], hover: None, traces: &[] };
    let mut out = DrawList::default();
    let t = std::time::Instant::now();
    if mode3 {
        v3.perspective = set.perspective;
        v3.set(yaw.to_radians(), pitch.to_radians());
        v3.fit(&doc, [0.0; 2]);
        v3.render(&scene, &mut out);
    } else {
        v2.fit(&doc, [0.0; 2]);
        v2.render(&scene, &mut out);
    }
    eprintln!("drawn in {:?}", t.elapsed());
    println!("{}", out.to_svg(800.0, 600.0, &theme));
}
