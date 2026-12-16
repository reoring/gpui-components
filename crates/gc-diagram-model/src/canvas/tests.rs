use super::*;
use serde_json::json;

const BOARD: &str = r##"{
 "meta":{"rev":123456789012345678901234567890},
 "nodes":[
  {"id":"g","type":"group","x":-40,"y":-40,"width":600,"height":400,"background":"背景.png","backgroundStyle":"ratio"},
  {"id":"a","type":"text","x":0,"y":0,"width":120,"height":90,"text":"日本語","color":"6","plugin":[true,null,1e300]},
  {"id":"b","type":"file","x":200,"y":0,"width":90,"height":90,"file":"A.md","subpath":"#Chapter 1"},
  {"id":"c","type":"link","x":340,"y":0,"width":90,"height":90,"url":"https://example.org/"}],
 "edges":[{"id":"x","fromNode":"a","toNode":"b","color":"#aa33FF","toEnd":"none","fromSide":"top","note":true}]
}"##;

#[test]
fn edits_keep_extensions_order_and_references() {
    let source = apply(
        BOARD,
        &json!({"op":"upsert_node","node":{"id":"a","text":"新","color":null}}),
    )
    .unwrap();
    let source = apply(
        &source,
        &json!({"op":"upsert_edge","edge":{"id":"x","label":"説明"}}),
    )
    .unwrap();
    assert!(source.contains("123456789012345678901234567890"));
    assert!(source.contains("[true,null,1e300]"));
    let scene = Canvas::parse(&source).unwrap();
    assert_eq!(scene.nodes()[1].caption(), "新");
    assert_eq!(scene.nodes()[1].text("color"), "");
    assert_eq!(scene.endpoints(), &[(1, 2)]);
    assert_eq!(scene.edges()[0].caption(), "説明");
    assert!(scene.edges()[0].extra.contains_key("note"));
    let source = apply(&source, &json!({"op":"remove_node","id":"b"})).unwrap();
    let scene = Canvas::parse(&source).unwrap();
    assert!(scene.edges().is_empty());
    assert_eq!(scene.nodes()[2].text("id"), "c");
}

#[test]
fn optional_collections_creation_removal_and_group_movement() {
    assert_eq!(Canvas::parse("{}").unwrap().json().unwrap(), "{}");
    let card = json!({"id":"x","type":"text","x":1,"y":1,"width":80,"height":80,"text":""});
    let source = apply("{}", &json!({"op":"upsert_node","node":card})).unwrap();
    let mut group = card;
    group["type"] = json!("group");
    group["id"] = json!("g");
    group["x"] = json!(0);
    group["width"] = json!(90);
    let source = apply(&source, &json!({"op":"upsert_node","node":group})).unwrap();
    let scene = Canvas::parse(&source).unwrap();
    assert_eq!(scene.nodes()[0].text("id"), "g");
    let mut rects = scene.rects().to_owned();
    assert!(rects[0].encloses(rects[1]));
    for rect in &mut rects {
        rect.y -= 30;
    }
    let moved = scene.reframe(&rects).unwrap();
    assert_eq!(
        Canvas::parse(&moved.json().unwrap()).unwrap().rects(),
        &rects
    );
    let removed = apply(BOARD, &json!({"op":"remove_edge","id":"x"})).unwrap();
    assert!(Canvas::parse(&removed).unwrap().edges().is_empty());
}

#[test]
fn rebase_keeps_current_first_in_the_same_gap_and_preserves_stacking() {
    let insert = |id: &str| {
        let anchor = r#"{"id":"b","#;
        let card = json!({"id":id,"type":"text","text":id,"x":0,"y":0,"width":80,"height":80});
        BOARD.replace(anchor, &format!("{card},{anchor}"))
    };
    let merged = Canvas::parse(&insert("local"))
        .unwrap()
        .rebase(BOARD, &insert("current"))
        .unwrap();
    assert!(merged.contains("123456789012345678901234567890"));
    let canvas = Canvas::parse(&merged).unwrap();
    assert_eq!(
        canvas
            .nodes()
            .iter()
            .map(|node| node.text("id"))
            .collect::<Vec<_>>(),
        ["g", "a", "current", "local", "b", "c"]
    );
    assert_eq!(canvas.endpoints(), &[(1, 4)]);
}

#[test]
fn rebase_rejects_collisions_metadata_changes_and_new_dangling_edges() {
    let deleted = apply(BOARD, &json!({"op":"remove_node","id":"a"})).unwrap();
    let added_edge = apply(
        BOARD,
        &json!({"op":"upsert_edge",
        "edge":{"id":"new","fromNode":"b","toNode":"a"}}),
    )
    .unwrap();
    let edited = BOARD.replace("日本語", "local");
    let current = BOARD.replace("日本語", "current");
    for (ours, theirs) in [
        (&edited, &current),
        (&edited, &deleted),
        (&deleted, &current),
        (&added_edge, &deleted),
        (&BOARD.replace("rev", "changed"), &current),
    ] {
        assert!(Canvas::parse(ours).unwrap().rebase(BOARD, theirs).is_none());
    }
}

#[test]
fn invalid_records_and_dangling_edits_are_rejected() {
    for source in [
        "[]",
        "null",
        r#"{"nodes":null}"#,
        r#"{"nodes":[{}]}"#,
        r#"{"edges":[{"id":"e","fromNode":"x","toNode":"x"}]}"#,
    ] {
        assert!(validate(source).is_err());
    }
    for (name, value) in [
        ("x", json!(0.5)),
        ("height", json!(0)),
        ("text", json!(null)),
        ("color", json!("7")),
        ("id", json!("g")),
        ("type", json!("movie")),
    ] {
        let mut data: Value = serde_json::from_str(BOARD).unwrap();
        data["nodes"][1][name] = value;
        assert!(validate(&data.to_string()).is_err(), "{name}");
    }
    for patch in [
        json!({"fromNode":"missing"}),
        json!({"toSide":"start"}),
        json!({"fromEnd":"circle"}),
        json!({"label":42}),
    ] {
        let mut edge = patch;
        edge["id"] = json!("x");
        assert!(apply(BOARD, &json!({"op":"upsert_edge","edge":edge})).is_err());
    }
    assert!(
        apply(
            BOARD,
            &json!({"op":"upsert_node","node":{"id":"b","subpath":"oops"}})
        )
        .is_err()
    );
    assert!(
        apply(
            BOARD,
            &json!({"op":"upsert_node","node":{"id":"g","backgroundStyle":"stretch"}})
        )
        .is_err()
    );
}

#[test]
fn system_open_is_limited_to_web_links() {
    for url in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://u:p@example.org",
        "https://t\nest",
    ] {
        assert_eq!(web_link(url), None);
    }
    assert_eq!(
        web_link("https://example.org").as_deref(),
        Some("https://example.org/")
    );
}
