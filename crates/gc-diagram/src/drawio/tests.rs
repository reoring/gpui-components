use std::io::Write;

use base64::{Engine, engine::general_purpose::STANDARD};
use flate2::{Compression, write::DeflateEncoder};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use super::{MAX_SOURCE, svg, xml};

const MODEL: &str = r##"<mxGraphModel><root>
  <mxCell id="0"/><mxCell id="1" parent="0"/>
  <mxCell id="g" parent="1" vertex="1" style="group;">
    <mxGeometry x="100" y="10" width="300" height="100" as="geometry"/>
  </mxCell>
  <object id="a" label="&lt;b&gt;日本語&lt;/b&gt;&lt;br&gt;A+B&amp;nbsp;&amp;amp; C">
    <mxCell parent="g" vertex="1" style="rounded=1;html=1;fillColor=#dae8fc;strokeColor=#6c8ebf;">
      <mxGeometry x="10" y="20" width="80" height="40" as="geometry"/>
    </mxCell>
  </object>
  <mxCell id="b" parent="g" vertex="1" style="ellipse;" value="完了">
    <mxGeometry x="210" y="20" width="80" height="40" as="geometry"/>
  </mxCell>
  <mxCell id="e" parent="g" edge="1" source="a" target="b" style="dashed=1;endArrow=block;" value="次へ">
    <mxGeometry relative="1" as="geometry"/>
  </mxCell>
</root></mxGraphModel>"##;

fn packed(uri: &str) -> String {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(uri.as_bytes()).unwrap();
    STANDARD.encode(encoder.finish().unwrap())
}

#[test]
fn bare_plain_and_compressed_pages_draw_the_same_graph() {
    let bare = svg(MODEL).unwrap();
    let plain =
        format!(r#"<mxfile compressed="false"><diagram name="Page-1">{MODEL}</diagram></mxfile>"#);
    let uri = utf8_percent_encode(MODEL, NON_ALPHANUMERIC).to_string();
    let compressed = format!("<mxfile><diagram>\n{}\n</diagram></mxfile>", packed(&uri));
    assert_eq!(svg(&plain).unwrap(), bare);
    assert_eq!(svg(&compressed).unwrap(), bare);
    let doc = xml(&bare).unwrap();
    let root = doc.root_element();
    for attr in ["width", "height", "viewBox"] {
        assert!(root.has_attribute(attr));
    }
    let labels = doc
        .descendants()
        .filter(|n| n.has_tag_name("tspan"))
        .filter_map(|n| n.text())
        .collect::<Vec<_>>();
    assert_eq!(labels, ["日本語", "A+B\u{a0}& C", "完了", "次へ"]);
    assert!(bare.contains("fill=\"#dae8fc\""));
    assert!(bare.contains("stroke=\"#6c8ebf\""));
    assert!(bare.contains("<ellipse"));
    assert!(bare.contains("stroke-dasharray"));
    let shaft = doc
        .descendants()
        .find(|n| n.has_attribute("stroke-dasharray"))
        .unwrap();
    assert_eq!(shaft.attribute("d"), Some("M190 50 L301.882 50"));
    assert!(!bare.contains("<b>"));
}

#[test]
fn page_stack_resolves_relative_vertices_and_group_waypoints() {
    let second = r#"<mxGraphModel><root>
      <mxCell id="a" parent="g" vertex="1" style="rhombus;rotation=30;flipH=1;">
        <mxGeometry relative="1" x="0.5" y="0.25" width="20" height="20">
          <mxPoint as="offset" x="-10" y="-10"/>
        </mxGeometry>
      </mxCell>
      <mxCell id="g" vertex="1" style="group;"><mxGeometry x="-20" y="-40" width="200" height="100"/></mxCell>
      <mxCell id="b" parent="g" edge="1" style="endArrow=none;">
        <mxGeometry relative="1"><mxPoint as="sourcePoint" x="10" y="10"/>
          <Array as="points"><mxPoint x="40" y="10"/></Array>
          <mxPoint as="targetPoint" x="40" y="60"/>
        </mxGeometry>
      </mxCell>
      <mxCell vertex="1" parent="b" style="edgeLabel;" value="右折"><mxGeometry relative="1" x="-0.25"/></mxCell>
    </root></mxGraphModel>"#;
    let pages = format!("<mxfile><diagram>{MODEL}</diagram><diagram>{second}</diagram></mxfile>");
    let result = svg(&pages).unwrap();
    assert!(result.contains("日本語"));
    assert!(result.contains("<polygon"));
    assert!(result.contains("rotate(30 80 -15)"));
    assert!(result.contains("scale(-1 1)"));
    assert!(result.contains("M-10 -30 L20 -30 L20 20"));
    let label = xml(&result).unwrap();
    let turn = label
        .descendants()
        .find(|n| n.has_tag_name("tspan") && n.text() == Some("右折"))
        .unwrap();
    assert_eq!(turn.attribute("x"), Some("20"));
    assert!((turn.attribute("y").unwrap().parse::<f64>().unwrap() + 25.2).abs() < 1e-9);
}

#[test]
fn malformed_input_external_resources_and_cycles_fail_closed() {
    for input in [
        "<mxGraphModel>",
        "<mxGraphModel><root/></mxGraphModel>",
        "<mxfile><diagram>!not base64!</diagram></mxfile>",
        "<mxfile><diagram>YQ==</diagram></mxfile>",
        "<!DOCTYPE mxGraphModel [<!ENTITY X SYSTEM 'file:///private'>]><mxGraphModel><root>&X;</root></mxGraphModel>",
    ] {
        assert!(svg(input).is_none());
    }
    for invalid in [
        MODEL.replace("rounded=1", "image=https://example.invalid/remote.png"),
        MODEL.replace("#dae8fc", "url(https://example.invalid)"),
        MODEL.replace("日本語", "&lt;img src='file:///private'&gt;"),
        MODEL.replace("id=\"g\" parent=\"1\"", "id=\"g\" parent=\"a\""),
        MODEL.replace("source=\"a\"", "source=\"unknown\""),
        MODEL.replace("height=\"40\"", "height=\"NaN\""),
        MODEL.replace("width=\"80\"", "width=\"-80\""),
    ] {
        assert!(svg(&invalid).is_none());
    }
}

#[test]
fn inflation_is_bounded_even_when_the_model_would_otherwise_fit() {
    let uri = utf8_percent_encode(MODEL, NON_ALPHANUMERIC).to_string();
    for padding in ["%20".repeat(MAX_SOURCE), "a".repeat(MAX_SOURCE)] {
        // A comment before the model leaves the XML and drawing valid; only
        // the URI bound, then the decoded XML bound, should reject it.
        let encoded = packed(&format!("%3C%21--{padding}--%3E{uri}"));
        let input = format!("<mxfile><diagram>{encoded}</diagram></mxfile>");
        assert!(input.len() < MAX_SOURCE);
        assert!(svg(&input).is_none());
    }
}

#[test]
fn rejects_bad_percent_escapes_and_trailing_deflate_data() {
    let uri = utf8_percent_encode(MODEL, NON_ALPHANUMERIC).to_string();
    let malformed = packed(&uri.replace("A%2BB", "A%ZZB"));
    let mut extra = STANDARD.decode(packed(&uri)).unwrap();
    extra.push(0);
    for bytes in [malformed, STANDARD.encode(extra)] {
        assert!(svg(&format!("<diagram>{bytes}</diagram>")).is_none());
    }
}

#[test]
fn diagonal_return_leaves_the_near_side_and_masks_its_vertical_leg() {
    let result = svg(r##"<mxGraphModel background="#fafafa"><root>
        <mxCell id="a" vertex="1"><mxGeometry x="325" y="460" width="120" height="80"/></mxCell>
        <mxCell id="b" vertex="1"><mxGeometry x="130" y="270" width="120" height="60"/></mxCell>
        <mxCell id="e" source="a" target="b" edge="1" style="edgeStyle=orthogonalEdgeStyle;rounded=1;jettySize=auto;strokeWidth=1.25;dashed=1;endArrow=blockThin;endSize=7;fontSize=11;labelPadding=0 4"/>
        <mxCell vertex="1" parent="e" style="edgeLabel;inheritText=1;defaultLabelBackgroundColor=page" value="再提出">
          <mxGeometry relative="1" x="0.2459"/>
        </mxCell>
    </root></mxGraphModel>"##).unwrap();
    let doc = xml(&result).unwrap();
    let shaft = doc
        .descendants()
        .find(|n| n.has_attribute("stroke-dasharray"))
        .unwrap();
    assert!(
        shaft
            .attribute("d")
            .unwrap()
            .starts_with("M325 500 L200 500 Q190 500 190 490 L190 339.")
    );
    let label = doc.descendants().find(|n| n.has_tag_name("text")).unwrap();
    assert_eq!(label.attribute("font-size"), Some("11"));
    let backdrop = label.prev_sibling_element().unwrap();
    assert_eq!(backdrop.attribute("fill"), Some("#fafafa"));
    assert_eq!(backdrop.attribute("width"), Some("41"));
    let span = label.first_element_child().unwrap();
    assert_eq!(span.attribute("x"), Some("190"));
    let y = span.attribute("y").unwrap().parse::<f64>().unwrap();
    assert!((y - 449.4).abs() < 0.1);
    let head = shaft.next_sibling_element().unwrap();
    assert_eq!(head.attribute("stroke-width"), Some("1.25"));
    assert_eq!(
        head.first_element_child().unwrap().attribute("d"),
        Some("M0 0 L-8.25 2.75 -8.25 -2.75Z")
    );
}

#[test]
fn bounded_labels_avoid_the_cylinder_cap_and_document_wave() {
    let result = svg(r#"<mxGraphModel><root>
        <mxCell id="a" vertex="1" style="shape=cylinder3;boundedLbl=1;size=15;" value="DB"><mxGeometry width="60" height="80"/></mxCell>
        <mxCell id="b" vertex="1" style="shape=document;boundedLbl=1;" value="Doc"><mxGeometry x="100" width="120" height="80"/></mxCell>
    </root></mxGraphModel>"#).unwrap();
    let doc = xml(&result).unwrap();
    assert_eq!(
        doc.root_element()
            .first_element_child()
            .unwrap()
            .attribute("fill"),
        Some("white")
    );
    let mut labels = doc
        .descendants()
        .filter(|n| n.has_tag_name("tspan"))
        .map(|n| n.attribute("y").unwrap().parse::<f64>().unwrap());
    assert!((labels.next().unwrap() - 57.55).abs() < 0.01);
    assert!((labels.next().unwrap() - 32.8).abs() < 0.01);
    let mut paths = doc.descendants().filter(|n| n.has_tag_name("path"));
    assert_eq!(paths.nth(1).unwrap().attribute("fill"), Some("none"));
    assert_eq!(
        paths
            .next()
            .unwrap()
            .attribute("d")
            .unwrap()
            .matches('Q')
            .count(),
        2
    );
}
