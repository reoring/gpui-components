use serde_json::json;

use super::*;

fn bars() -> Value {
    json!({
        "title":"地域別 <売上>", "width":300, "height":200,
        "data":{"values":[{"name":"東京", "v":5},{"name":"大阪", "v":-3},{"name":"東京", "v":2}]},
        "mark":"bar",
        "encoding":{
            "x":{"field":"name","type":"nominal","sort":null},
            "y":{"field":"v","type":"quantitative","aggregate":"sum","axis":{"title":"売上 (円)"}}
        }
    })
}

fn rendered(spec: &Value) -> String {
    let xml = svg(&spec.to_string()).expect("supported Vega-Lite chart");
    roxmltree::Document::parse(&xml).expect("well-formed SVG");
    xml
}

fn scale(spec: &Value, i: usize) -> Scale<'_> {
    let layer = Layer::parse(spec, spec, &mut 4096).unwrap();
    Scale::build(&[layer], i).unwrap()
}

#[test]
fn negative_bars_meet_aggregated_positive_bars_at_zero() {
    let xml = rendered(&bars());
    let doc = roxmltree::Document::parse(&xml).unwrap();
    let rects: Vec<_> = doc
        .descendants()
        .filter(|n| n.has_tag_name("rect"))
        .collect();
    assert_eq!(rects.len(), 2);
    assert_eq!(rects[0].attribute("y"), Some("0.00"));
    assert_eq!(rects[0].attribute("height"), Some("140.00"));
    assert_eq!(rects[1].attribute("y"), Some("140.00"));
    assert_eq!(rects[1].attribute("height"), Some("60.00"));
    assert!(xml.contains("地域別 &lt;売上&gt;") && xml.contains("売上 (円)"));
}

#[test]
fn categories_follow_sorted_numbers_insertion_order_explicit_lists_and_measure_sort() {
    let mut spec = bars();
    spec["data"]["values"] = json!([{"name":10,"v":4},{"name":2,"v":3},{"name":5,"v":6}]);
    let labels = |spec: &Value| {
        scale(spec, X)
            .ticks
            .into_iter()
            .map(|(_, s)| s)
            .collect::<Vec<_>>()
    };
    assert_eq!(labels(&spec), ["10", "2", "5"]);
    spec["encoding"]["x"]
        .as_object_mut()
        .unwrap()
        .remove("sort");
    assert_eq!(labels(&spec), ["2", "5", "10"]);
    spec["encoding"]["x"]["sort"] = json!("-y");
    assert_eq!(labels(&spec), ["5", "10", "2"]);
    spec["encoding"]["x"]["sort"] = json!([2, 10, 5]);
    assert_eq!(labels(&spec), ["2", "10", "5"]);
    spec["encoding"]["x"]["scale"] = json!({"type":"band", "domain":[5,2,7,10]});
    assert_eq!(labels(&spec), ["5", "2", "7", "10"]);
    assert_eq!(scale(&spec, X).pos(Cell::Number(2.)), Some(0.375));
}

#[test]
fn finite_scales_handle_constant_values_extreme_ranges_and_transformed_domains() {
    let mut spec = bars();
    spec["data"]["values"] = json!([{"name":"A", "v":0}]);
    assert_eq!(scale(&spec, Y).pos(Cell::Number(0.)), Some(0.5));
    spec["encoding"]["y"]["scale"] = json!({"domain":[-1e308,1e308]});
    let y = scale(&spec, Y);
    assert_eq!(y.pos(Cell::Number(0.)), Some(0.5));
    assert_eq!(y.pos(Cell::Number(-1e308)), Some(1.));
    assert_eq!(y.pos(Cell::Number(1e308)), Some(0.));
    let xml = rendered(&spec);
    assert!(!xml.contains("NaN") && !xml.contains("inf"));
    spec["encoding"]["y"]["scale"] = json!({"type":"log", "domain":[1,100], "reverse":true});
    assert!((scale(&spec, Y).pos(Cell::Number(10.)).unwrap() - 0.5).abs() < 1e-12);
    assert!(svg(&spec.to_string()).is_none(), "zero on log axis");
    spec["encoding"]["y"]["scale"] = json!({"type":"sqrt", "domain":[0,100]});
    assert_eq!(scale(&spec, Y).pos(Cell::Number(25.)), Some(0.5));
    spec["data"]["values"] = json!([{"name":"A", "v":1e308},{"name":"A", "v":1e308}]);
    assert!(svg(&spec.to_string()).is_none(), "overflowing aggregate");
}

#[test]
fn spreadsheet_values_keep_units_and_format_percentages_only_once() {
    let mut spec = bars();
    spec["data"]["values"] = json!([{"name":"A", "v":"1,500 kg"},{"name":"A", "v":"500 kg"}]);
    spec["encoding"]["y"]["axis"]["format"] = json!(",.1f");
    assert!(rendered(&spec).contains("2,000.0 kg"));
    spec["data"]["values"][0]["v"] = json!("25%");
    assert!(svg(&spec.to_string()).is_none(), "incompatible units");
    spec["data"]["values"][1]["v"] = json!("75%");
    spec["encoding"]["y"]["axis"]["format"] = json!(".0%");
    assert!(rendered(&spec).contains(">100%</text>"));
    spec["data"]["values"][0]["v"] = json!("1,20%");
    assert!(svg(&spec.to_string()).is_none());
}

#[test]
fn layers_share_scales_and_lines_separate_detail_groups_in_sorted_order() {
    let spec = json!({
        "width":200, "height":100,
        "data":{"values":[{"x":2,"y":2,"k":"B"},{"x":1,"y":1,"k":"A"},
                          {"x":1,"y":3,"k":"B"},{"x":2,"y":4,"k":"A"}]},
        "encoding":{"x":{"field":"x","type":"quantitative"}},
        "layer":[
            {"mark":"line","encoding":{"y":{"field":"y"},"detail":{"field":"k"}}},
            {"mark":"point","data":{"values":[{"x":2,"v":8}]},"encoding":{"y":{"field":"v"}}},
            {"mark":{"type":"text","dy":-5},"encoding":{"y":{"field":"y"},"text":{"field":"y","format":"$.2f"}}}
        ]
    });
    let xml = rendered(&spec);
    assert!(xml.contains("M100.00 87.50L200.00 50.00"));
    assert!(xml.contains("M100.00 62.50L200.00 75.00"));
    assert!(xml.contains(r#"<circle cx="200.00" cy="0.00""#));
    assert!(xml.contains(">$4.00</text>"));
}

#[test]
fn stacked_areas_and_legend_share_the_category_palette() {
    let spec = json!({
        "mark":"area", "data":{"values":[{"x":1,"v":3,"c":"Z"},{"x":1,"v":2,"c":"A"},
                                         {"x":2,"v":2,"c":"Z"},{"x":2,"v":1,"c":"A"}]},
        "encoding":{"x":{"field":"x"},"y":{"field":"v"},
            "color":{"field":"c","type":"nominal","sort":null,
                     "scale":{"range":["#abc","#def"]},"legend":{"title":"Series"}}}
    });
    let xml = rendered(&spec);
    assert_eq!(xml.matches(r##"fill="#abc""##).count(), 2);
    assert_eq!(xml.matches(r##"fill="#def""##).count(), 2);
    assert!(xml.find(">Z</text>").unwrap() < xml.find(">A</text>").unwrap());
    assert!(xml.contains(">Series</text>") && xml.contains("M230.00 0.00L460.00 104.00"));
}

#[test]
fn dates_retain_real_elapsed_time_and_a_single_donut_slice_is_closed() {
    let line = json!({"mark":"line", "width":300,
        "data":{"values":[{"x":"2024-03-02","y":2},{"x":"2024-02-28","y":1},{"x":"2024-02-29","y":3}]},
        "encoding":{"x":{"field":"x","type":"temporal","axis":{"format":"%Y-%m-%d"}},"y":{"field":"y"}}});
    let xml = rendered(&line);
    assert!(xml.contains("2024-02-28") && xml.contains("L100.00 0.00"));
    let mut pie = json!({"mark":{"type":"arc","innerRadius":40},"data":{"values":[{"v":3}]},
        "encoding":{"theta":{"field":"v","type":"quantitative"}}});
    let xml = rendered(&pie);
    assert_eq!(xml.matches("A150.000 150.000").count(), 2);
    assert_eq!(xml.matches("A40.000 40.000").count(), 2);
    pie["data"]["values"][0]["v"] = json!(-1);
    assert!(svg(&pie.to_string()).is_none());
}

#[test]
fn unsafe_unsupported_and_unbounded_specs_stay_as_source() {
    for (key, value) in [
        (
            "data",
            json!({"url":"file:///data.json","values":[{"name":"A","v":1}]}),
        ),
        ("transform", json!([{"calculate":"datum.v * 2", "as":"v"}])),
        (
            "mark",
            json!({"type":"bar", "color":"url(https://example.com)"}),
        ),
        ("mark", json!("image")),
        ("width", json!(1e20)),
        (
            "encoding",
            json!({"x":{"field":"name"},"y":{"field":"v","bin":true}}),
        ),
        (
            "data",
            json!({"values":vec![json!({"name":"A","v":2});4097]}),
        ),
    ] {
        let mut spec = bars();
        spec[key] = value;
        assert!(svg(&spec.to_string()).is_none(), "{key}");
    }
}
