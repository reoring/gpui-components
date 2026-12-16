use super::*;

const IMPORT: &str = r##"{
  "type":"excalidraw","version":2,"source":"third-party","custom":{"info":"value"},
  "appState":{"viewBackgroundColor":"#123456","gridSize":20},
  "files":{"a":{"dataURL":"data:image/png;base64,AAAA"}},
  "elements":[
    {"id":"old","type":"rectangle","isDeleted":true},
    {"id":"hidden","type":"future","configuration":[1,2,3]},
    {"id":"box","type":"rectangle","x":-20,"y":10,"width":80,"height":40,"version":3,
     "boundElements":[{"id":"text","type":"text"}],"customData":{"precise":1.234567891}},
    {"id":"text","type":"text","x":0,"y":10,"containerId":"box","text":"日本\n語","originalText":"日本語","fontSize":16},
    {"id":"edge","type":"arrow","x":60,"y":20,"points":[[0,0],[-90,0],[-100,-40]],"startBinding":{"elementId":"box"}}
  ]
}"##;

#[test]
fn a_move_does_not_rebuild_the_document_or_unwrap_bound_text() {
    let before: Value = serde_json::from_str(IMPORT).unwrap();
    let mut scene = Scene::parse(IMPORT).unwrap();
    assert_eq!(scene.shapes().len(), 3);
    assert_eq!(scene.unsupported, 1);
    assert_eq!(scene.background, 0x123456ff);
    assert_eq!(scene.id(0), Some("box"));
    let mut text = scene.shapes()[1].clone();
    text.origin += Point::new(-80., 75.);
    let saved = scene
        .save(Edit::Replace(1, text), 500, "test", |_| Ok(()))
        .unwrap();
    let after: Value = serde_json::from_str(&saved).unwrap();
    for key in ["type", "version", "source", "custom", "appState", "files"] {
        assert_eq!(before[key], after[key]);
    }
    for i in [0, 1, 2, 4] {
        assert_eq!(before["elements"][i], after["elements"][i]);
    }
    let text = &after["elements"][3];
    assert_eq!(text["originalText"], "日本語");
    assert_eq!(text["text"], "日本\n語");
    assert_eq!(text["x"].as_f64(), Some(-80.));
    assert_eq!(text["updated"], 500);
}

#[test]
fn delete_rolls_back_all_references_on_a_conflict_and_detaches_on_success() {
    let mut scene = Scene::parse(IMPORT).unwrap();
    let before = scene.raw.clone();
    let result = scene.save(Edit::Delete(0), 501, "test", |_| Err("conflict".into()));
    assert_eq!(result.unwrap_err(), "conflict");
    assert_eq!(scene.raw, before);
    assert_eq!(scene.id(0), Some("box"));
    let saved = scene
        .save(Edit::Delete(0), 502, "test", |_| Ok(()))
        .unwrap();
    let reopened = Scene::parse(&saved).unwrap();
    assert_eq!(reopened.shapes().len(), 2);
    assert_eq!(reopened.id(0), Some("text"));
    let raw = &reopened.raw["elements"];
    assert_eq!(raw[2]["isDeleted"], true);
    assert_eq!(raw[2]["version"], 4);
    assert!(raw[3]["containerId"].is_null());
    assert!(raw[4]["startBinding"].is_null());
    assert_eq!(raw[1], before["elements"][1]);
}

#[test]
fn all_drawing_tools_round_trip_and_insertions_are_transactional() {
    let mut scene = Scene::parse(r#"{"elements":[]}"#).unwrap();
    let start = Point::new(100., -40.);
    for kind in [
        Kind::Rectangle,
        Kind::Ellipse,
        Kind::Diamond,
        Kind::Line,
        Kind::Arrow,
        Kind::Freedraw,
        Kind::Text,
    ] {
        let mut shape = Shape::new(kind, start);
        if kind == Kind::Text {
            shape.set_text("複数行\n& <text>".into());
        } else {
            shape.draw_to(start, start + Point::new(-45., 8.)).unwrap();
            shape
                .draw_to(start, start + Point::new(-35., -12.))
                .unwrap();
        }
        shape.stroke = 0xfedcba80;
        shape.fill = 0x345678ff;
        let count = scene.shapes().len();
        assert!(
            scene
                .save(Edit::Insert(shape.clone()), 1, "test", |_| Err(
                    "I/O error".into()
                ))
                .is_err()
        );
        assert_eq!(scene.shapes().len(), count);
        let saved = scene
            .save(Edit::Insert(shape), 1, "test", |_| Ok(()))
            .unwrap();
        let reopened = Scene::parse(&saved).unwrap();
        assert_eq!(reopened.shapes(), scene.shapes());
        assert_eq!(reopened.shapes().len(), count + 1);
        let element = &reopened.raw["elements"][count];
        assert_eq!(element["type"], kind.name());
        assert_eq!(element["strokeColor"], "#fedcba80");
        assert_eq!(element["backgroundColor"], "#345678");
        if kind.is_path() {
            assert_eq!(element["x"].as_f64(), Some(100.));
            assert_eq!(
                element["points"][1][0].as_f64(),
                Some(if kind == Kind::Freedraw { -45. } else { -35. })
            );
        }
    }
    assert_eq!(scene.raw["elements"][4]["endArrowhead"], "arrow");
    assert_eq!(scene.raw["elements"][5]["simulatePressure"], true);
    assert_eq!(scene.raw["elements"][6]["originalText"], "複数行\n& <text>");
}

#[test]
fn hit_and_resize_use_rotated_world_geometry_not_positive_path_widths() {
    let scene = Scene::parse(IMPORT).unwrap();
    let arrow = &scene.shapes()[2];
    assert_eq!(arrow.rect().min, Point::new(-40., -20.));
    assert_eq!(scene.hit(Point::new(-32., 12.), 2.), Some(2));
    assert!(!arrow.hit(Point::new(20., -12.), 2.));
    let mut resized = arrow.clone();
    resized.resize_from(arrow, Point::new(100., 40.));
    assert_eq!(resized.rect().min, arrow.rect().min);
    assert_eq!(resized.points()[2], Point::new(-200., -80.));
    let mut line = Shape::new(Kind::Line, Point::ZERO);
    line.draw_to(Point::ZERO, Point::new(-25., 0.)).unwrap();
    line.angle = std::f32::consts::FRAC_PI_2;
    let mut next = line.clone();
    let delta = Point::new(60., 40.);
    next.resize_from(&line, delta);
    assert!((line.rotated(line.origin) - next.rotated(next.origin)).length() < 0.001);
    assert!((line.grip() + delta - next.grip()).length() < 0.001);
}

#[test]
fn invalid_and_excessive_geometry_is_rejected_before_paint() {
    for source in [
        "not json",
        "{}",
        r#"{"type":"other","elements":[]}"#,
        r#"{"elements":[{"id":"x","type":"future"},{"id":"x","type":"future"}]}"#,
        r#"{"elements":[{"type":"text","x":0,"y":0,"text":"x","strokeColor":"url(file:///private)"}]}"#,
        r#"{"elements":[{"type":"line","x":0,"y":0,"points":[[0,0],null]}]}"#,
        r#"{"elements":[{"type":"line","x":0,"y":0,"points":[[0,0],[999999,1]],"strokeStyle":"dotted"}]}"#,
        r#"{"elements":[{"type":"ellipse","x":1e250,"y":0,"width":8,"height":9}]}"#,
    ] {
        assert!(validate(source).is_err(), "{source}");
    }
    assert_eq!(color("#80f"), Some(0x8800ffff));
    assert_eq!(color("#aBc0"), Some(0xaabbcc00));
    assert_eq!(color("transparent"), Some(0));
}

#[test]
fn return_arrow_bulge_matches_hit_testing_and_never_fills_the_loop() {
    let scene = Scene::parse(r##"{"elements":[
        {"type":"arrow","x":770,"y":477,"points":[[0,0],[0,104],[-306,104],[-303,-51]],"backgroundColor":"#b2f2bb","strokeStyle":"dashed","roundness":{"type":2}},
        {"type":"line","x":0,"y":0,"points":[[0,0],[10,50],[100,20]],"backgroundColor":"#abc"},
        {"type":"line","x":0,"y":0,"points":[[0,0],[10,50],[100,20],[0,0]],"backgroundColor":"#abc"}
    ]}"##).unwrap();
    let arrow = &scene.shapes()[0];
    assert!(!arrow.has_interior());
    assert!(!scene.shapes()[1].has_interior());
    assert!(scene.shapes()[2].has_interior());
    assert!(arrow.bounds().max.y > 596.);
    assert_eq!(scene.hit(Point::new(617., 597.), 2.), Some(0));
    assert_eq!(scene.hit(Point::new(617., 581.), 2.), None);
    let [left, tip, right] = arrow.arrowheads().next().unwrap();
    assert_eq!(tip, Point::new(467., 426.));
    assert!(left.y > tip.y && right.y > tip.y);
    assert!(((left - tip).length() - 25.).abs() < 0.01);
}

#[test]
fn moving_ink_preserves_pressure_and_does_not_inherit_a_line_dash() {
    let mut scene = Scene::parse(r##"{"elements":[
        {"type":"freedraw","x":0,"y":10,"seed":241,"points":[[0,0],[11,13],[14,24]],"pressures":[0.1,0.9,0.2],"simulatePressure":false,"strokeStyle":"dashed","backgroundColor":"#b2f2bb","strokeOptions":{"streamline":0.25}},
        {"type":"freedraw","x":123,"y":90,"points":[[0,0]],"strokeOptions":{"variability":"constant"}}
    ]}"##).unwrap();
    let mut pen = scene.shapes()[0].clone();
    assert_eq!(pen.dash, None);
    assert!(!pen.has_interior());
    assert_eq!(pen.pressures, [0.1, 0.9, 0.2]);
    assert_eq!(pen.streamline, 0.25);
    assert!(!pen.simulate_pressure);
    assert!(scene.shapes()[1].constant_width);
    assert_eq!(scene.hit(Point::new(123., 90.), 0.), Some(1));
    pen.origin.x += 20.;
    let saved = scene
        .save(Edit::Replace(0, pen.clone()), 3, "test", |_| Ok(()))
        .unwrap();
    assert_eq!(Scene::parse(&saved).unwrap().shapes()[0], pen);
}

#[test]
fn remeasuring_centered_text_preserves_its_anchor_across_save() {
    let mut scene = Scene::parse(r#"{"elements":[{"type":"text","x":20,"y":10,"text":"確認","width":40,"height":25,"fontSize":20,"textAlign":"center","verticalAlign":"middle","strokeStyle":"dashed","fontFamily":5}]}"#).unwrap();
    let before = &scene.shapes()[0];
    let center = before.rect().center();
    assert_eq!(before.dashed_length(), 0.);
    let mut after = before.clone();
    after.set_text_measured("確認済み\n公開".into(), |line| {
        line.chars().count() as f32 * 20.
    });
    after.keep_text_anchor(before);
    let saved = scene
        .save(Edit::Replace(0, after), 10, "test", |_| Ok(()))
        .unwrap();
    let reopened = Scene::parse(&saved).unwrap();
    assert_eq!(reopened.shapes()[0].rect().center(), center);
    assert_eq!(reopened.shapes()[0].rect().size(), Point::new(80., 50.));
}
