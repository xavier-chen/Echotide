//! The wave is a single static SVG, rasterized when the panel opens. No animation timer.
use std::fmt::Write;
pub fn waves() -> slint::Image {
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="824" height="202" viewBox="0 0 824 202">
    <defs>
    <linearGradient id="sky" x1="0" x2="1" y1="0.2" y2="0.8">
      <stop stop-color="#191939"/><stop offset=".55" stop-color="#282358"/><stop offset="1" stop-color="#39358a"/>
    </linearGradient>
    <radialGradient id="nebula"><stop stop-color="#7451fa" stop-opacity=".85"/><stop offset="1" stop-color="#7257ff" stop-opacity="0"/></radialGradient>
    <radialGradient id="glow"><stop stop-color="#508aff" stop-opacity=".6"/><stop offset="1" stop-color="#452efd" stop-opacity="0"/></radialGradient>
    <linearGradient id="a"><stop stop-color="#8778ff" stop-opacity="0"/><stop offset=".23" stop-color="#8795ff"/><stop offset=".56" stop-color="#b6eeff"/><stop offset=".87" stop-color="#ba6dff"/><stop offset="1" stop-color="#fdcdfb"/></linearGradient>
    <linearGradient id="b"><stop stop-color="#9060ff" stop-opacity="0"/><stop offset=".32" stop-color="#9462ff"/><stop offset=".72" stop-color="#ffacec"/><stop offset="1" stop-color="#889dff"/></linearGradient>
    <linearGradient id="c"><stop stop-color="#6353fe" stop-opacity="0"/><stop offset=".42" stop-color="#6ebdff"/><stop offset=".78" stop-color="#5cf8ff"/><stop offset="1" stop-color="#9f99ff"/></linearGradient>
    <clipPath id="mask"><rect width="824" height="202" rx="22"/></clipPath></defs>
    <g clip-path="url(#mask)"><rect width="824" height="202" fill="url(#sky)"/>
    <ellipse fill="url(#nebula)" cx="648" cy="161" rx="315" ry="149"/><ellipse fill="url(#glow)" cx="780" cy="22" rx="210" ry="164"/>"##,
    );
    for i in 0..118 {
        let x = 340 + i * 173 % 480;
        let y = (i * i * 67 + 167 * i + 11) % 200;
        let a = 0.15 + (i % 7) as f64 * 0.065;
        let r = if i % 8 == 1 { 1.15 } else { 0.55 };
        write!(
            svg,
            r#"<circle cx="{x}" cy="{y}" r="{r}" fill="white" opacity="{a}"/>"#
        )
        .unwrap();
    }
    for i in 0..50 {
        let t = i as f32 / 49.;
        let a = 0.20 + 0.60 * t * t;
        for (id, path) in [
            (
                "a",
                format!(
                    "M340 108 C410 {} 472 {} 566 {} S712 {} 867 {}",
                    200. - 122. * t,
                    12. + 172. * t,
                    87. + 60. * t,
                    238. - 288. * t,
                    60. + 115. * t
                ),
            ),
            (
                "b",
                format!(
                    "M345 114 C410 {} 464 {} 610 {} S768 {} 841 {}",
                    28. + 185. * t,
                    242. - 275. * t,
                    135. - 56. * t,
                    40. + 190. * t,
                    81. - 72. * t
                ),
            ),
            (
                "c",
                format!(
                    "M350 115 C496 {} 532 {} 631 {} S781 {} 851 {}",
                    133. + 40. * t,
                    168. - 159. * t,
                    140. - 8. * t,
                    24. + 80. * t,
                    146. - 90. * t
                ),
            ),
        ] {
            write!(svg,r#"<path d="{path}" stroke="url(#{id})" opacity="{a:.2}" stroke-width="0.86" fill="none"/>"#).unwrap();
        }
    }
    svg.push_str("</g></svg>");
    slint::Image::load_from_svg_data(svg.as_bytes()).expect("valid wave")
}
