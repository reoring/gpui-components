use gc_catalog::{derive_catalog, lookup, search};
use gc_contract::{ComponentKind, ErrorCode, KIT_VERSION, MethodDoc, TraitDoc};
use serde_json::{Value, json};

fn item(id: u64, name: &str, inner: Value) -> Value {
    json!({"id":id,"crate_id":0,"name":name,"visibility":"public","docs":null,"inner":inner})
}

fn implementation(trait_id: Option<u64>, target: u64, items: &[u64]) -> Value {
    json!({"impl": {
        "trait": trait_id.map(|id| json!({"id":id,"path":"trait","args":null})),
        "for":{"resolved_path":{"path":"Button","id":target,"args":null}},
        "items":items,"blanket_impl":null,"is_synthetic":false,"is_negative":false
    }})
}

fn fixture() -> Value {
    json!({
        "format_version":61,"crate_version":KIT_VERSION,"root":0,
        "index": {
            "0":item(0,"gpui_component",json!({"module":{"items":[10]}})),
            "10":item(10,"widgets",json!({"module":{"items":[1]}})),
            "1":item(1,"Button",json!({"struct":{"impls":[2,3]}})),
            "2":item(2,"",implementation(Some(100),1,&[])),
            "3":item(3,"",implementation(None,1,&[]))
        },
        "paths": {
            "1":{"path":["gpui_component","widgets","Button"]},
            "100":{"path":["gpui","element","IntoElement"]}
        }
    })
}

fn method(id: u64, name: &str, inputs: Value, output: Value) -> Value {
    item(
        id,
        name,
        json!({"function":{
            "sig":{"inputs":inputs,"output":output,"is_c_variadic":false},
            "generics":{"params":[],"where_predicates":[]},
            "header":{"is_const":false,"is_unsafe":false,"is_async":false,"abi":"Rust"}
        }}),
    )
}

#[test]
fn constructors_and_builders_exclude_borrowed_receivers_other_returns_and_private_methods() {
    let mut source = fixture();
    let self_type = json!({"generic":"Self"});
    source["index"]["20"] = method(20, "new", json!([]), self_type.clone());
    source["index"]["21"] = method(
        21,
        "label",
        json!([["self",self_type],["label",{"impl_trait":[{"trait_bound":{
            "trait":{"path":"Into","id":101,"args":{"angle_bracketed":{"args":[{"type":{"resolved_path":{"path":"SharedString","id":102,"args":null}}}],"constraints":[]}}},
            "generic_params":[],"modifier":"none"
        }}]}]]),
        self_type.clone(),
    );
    source["index"]["22"] = method(
        22,
        "borrow",
        json!([["self",{"borrowed_ref":{"lifetime":null,"is_mutable":false,"type":self_type}}]]),
        self_type.clone(),
    );
    source["index"]["23"] = method(
        23,
        "mutate",
        json!([["self",{"borrowed_ref":{"lifetime":null,"is_mutable":true,"type":self_type}}]]),
        self_type.clone(),
    );
    source["index"]["24"] = method(
        24,
        "finish",
        json!([["self", self_type]]),
        json!({"primitive":"bool"}),
    );
    source["index"]["25"] = method(25, "private", json!([["self", self_type]]), self_type);
    source["index"]["25"]["visibility"] = json!("default");
    source["index"]["3"]["inner"]["impl"]["items"] = json!([20, 21, 22, 23, 24, 25]);
    let catalog = derive_catalog(&source.to_string(), &[]).unwrap();
    let button = &catalog.components[0];
    assert_eq!(
        button
            .constructors
            .iter()
            .map(|method| method.name.as_str())
            .collect::<Vec<_>>(),
        ["new"]
    );
    assert_eq!(button.builders.len(), 1);
    assert_eq!(
        button.builders[0].signature,
        "pub fn label(self, label: impl Into<SharedString>) -> Self"
    );
}

#[test]
fn shortest_public_path_follows_private_module_globs_and_named_reexports() {
    let mut source = fixture();
    source["index"]["10"]["visibility"] = json!({"restricted":{"parent":0,"path":"crate"}});
    source["index"]["0"]["inner"]["module"]["items"] = json!([10, 30, 31]);
    source["index"]["30"] = item(
        30,
        "",
        json!({"use":{"id":10,"name":"widgets","source":"widgets","is_glob":true}}),
    );
    source["index"]["31"] = item(
        31,
        "",
        json!({"use":{"id":1,"name":"B","source":"widgets::Button","is_glob":false}}),
    );
    let catalog = derive_catalog(&source.to_string(), &[]).unwrap();
    assert_eq!(catalog.components[0].path, "gpui_kit::component::B");
    assert_eq!(catalog.components[0].name, "Button");
    source["index"]["0"]["inner"]["module"]["items"] = json!([10, 30]);
    assert_eq!(
        derive_catalog(&source.to_string(), &[]).unwrap().components[0].path,
        "gpui_kit::component::Button"
    );
    source["index"]["0"]["inner"]["module"]["items"] = json!([10]);
    assert!(
        derive_catalog(&source.to_string(), &[])
            .unwrap()
            .components
            .is_empty()
    );
}

#[test]
fn shorter_path_wins_name_collision_and_blanket_impls_do_not_discover_components() {
    let mut source = fixture();
    source["index"]["0"]["inner"]["module"]["items"] = json!([10, 11]);
    source["index"]["11"] = item(11, "nested", json!({"module":{"items":[12]}}));
    source["index"]["12"] = item(12, "controls", json!({"module":{"items":[21]}}));
    source["index"]["21"] = item(21, "Button", json!({"struct":{"impls":[22]}}));
    source["index"]["22"] = item(22, "", implementation(Some(100), 21, &[]));
    source["paths"]["21"] = json!({"path":["gpui_component","nested","controls","Button"]});
    let catalog = derive_catalog(&source.to_string(), &[]).unwrap();
    assert_eq!(
        catalog
            .components
            .iter()
            .map(|component| component.name.as_str())
            .collect::<Vec<_>>(),
        ["Button", "controls::Button"]
    );
    assert_eq!(
        catalog.components[0].path,
        "gpui_kit::component::widgets::Button"
    );
    source["index"]["2"]["inner"]["impl"]["blanket_impl"] = json!({"generic":"T"});
    let catalog = derive_catalog(&source.to_string(), &[]).unwrap();
    assert_eq!(catalog.components.len(), 1);
    assert_eq!(
        catalog.components[0].path,
        "gpui_kit::component::nested::controls::Button"
    );

    source["index"]["10"]["inner"]["module"]["items"] = json!([1, 31, 33, 35]);
    source["index"]["31"] = item(31, "StatefulView", json!({"struct":{"impls":[32]}}));
    source["index"]["32"] = item(32, "", implementation(Some(101), 31, &[]));
    source["index"]["33"] = item(33, "OnceElement", json!({"struct":{"impls":[34]}}));
    source["index"]["34"] = item(34, "", implementation(Some(102), 33, &[]));
    // Its `IntoElement` is GPUI's blanket impl for every `Element`.
    source["index"]["35"] = item(35, "DrawnElement", json!({"struct":{"impls":[36, 37]}}));
    source["index"]["36"] = item(36, "", implementation(Some(103), 35, &[]));
    source["index"]["37"] = item(37, "", implementation(Some(100), 35, &[]));
    source["index"]["37"]["inner"]["impl"]["blanket_impl"] = json!({"generic":"T"});
    source["paths"]["31"] = json!({"path":["gpui_component","widgets","StatefulView"]});
    source["paths"]["33"] = json!({"path":["gpui_component","widgets","OnceElement"]});
    source["paths"]["35"] = json!({"path":["gpui_component","widgets","DrawnElement"]});
    source["paths"]["101"] = json!({"path":["gpui","window","Render"]});
    source["paths"]["102"] = json!({"path":["gpui","element","RenderOnce"]});
    source["paths"]["103"] = json!({"path":["gpui","element","Element"]});
    let catalog = derive_catalog(&source.to_string(), &[]).unwrap();
    assert_eq!(
        lookup(&catalog, "StatefulView").unwrap().kind,
        ComponentKind::View
    );
    assert_eq!(
        lookup(&catalog, "OnceElement").unwrap().kind,
        ComponentKind::Element
    );
    assert_eq!(
        lookup(&catalog, "DrawnElement").unwrap().kind,
        ComponentKind::Element
    );
    assert_eq!(
        lookup(&catalog, "Button").unwrap().kind,
        ComponentKind::Element
    );
}

#[test]
fn foreign_traits_join_by_path_not_numeric_id_and_require_definitions() {
    let mut source = fixture();
    source["index"]["1"]["inner"]["struct"]["impls"] = json!([2, 3, 4]);
    source["index"]["4"] = item(4, "", implementation(Some(200), 1, &[]));
    source["paths"]["200"] = json!({"path":["gpui_base","component_traits","Disableable"]});
    source["index"]["0"]["inner"]["module"]["items"] = json!([10, 201]);
    source["index"]["201"] = item(
        201,
        "",
        json!({"use":{"id":200,"name":"Disableable","source":"gpui_base::Disableable","is_glob":false}}),
    );
    let missing = derive_catalog(&source.to_string(), &[]).unwrap_err();
    assert_eq!(missing.code, ErrorCode::CatalogInvalid);
    assert!(
        missing
            .message
            .contains("gpui_base::component_traits::Disableable")
    );
    let extra = json!({"format_version":61,"crate_version":KIT_VERSION,"root":0,"index":{
        "0":item(0,"gpui_base",json!({"module":{"items":[2]}})),
        "2":item(2,"Disableable",json!({"trait":{"is_auto":false,"items":[3]}})),
        "3":method(3,"disabled",json!([["self",{"generic":"Self"}],["disabled",{"primitive":"bool"}]]),json!({"generic":"Self"}))
    },"paths":{"2":{"path":["gpui_base","component_traits","Disableable"]}}});
    let catalog = derive_catalog(&source.to_string(), &[&extra.to_string()]).unwrap();
    assert_eq!(
        catalog.components[0].traits[0].path,
        "gpui_kit::component::Disableable"
    );
    assert_eq!(catalog.components[0].traits[0].methods[0].name, "disabled");
    source["index"]["4"]["inner"]["impl"]["blanket_impl"] = json!({"generic":"T"});
    assert!(
        derive_catalog(&source.to_string(), &[]).unwrap().components[0]
            .traits
            .is_empty()
    );
}

#[test]
fn search_prioritizes_names_before_documentation_and_finds_trait_methods() {
    let mut catalog = derive_catalog(&fixture().to_string(), &[]).unwrap();
    let component = catalog.components[0].clone();
    for name in ["ButtonGroup", "IconButton", "Buton", "Other"] {
        let mut next = component.clone();
        next.name = name.into();
        next.summary = "button documentation".into();
        catalog.components.push(next);
    }
    let results = search(&catalog, "button", 20).unwrap();
    assert_eq!(
        results
            .results
            .iter()
            .map(|hit| hit.name.as_str())
            .collect::<Vec<_>>(),
        ["Button", "ButtonGroup", "IconButton", "Buton", "Other"]
    );
    // Both names are one edit from "buttn"; equal fuzzy scores use alphabetical order.
    let tied = search(&catalog, "buttn", 2).unwrap();
    assert_eq!(
        tied.results
            .iter()
            .map(|hit| hit.name.as_str())
            .collect::<Vec<_>>(),
        ["Buton", "Button"]
    );
    assert_eq!(lookup(&catalog, "BUTTON").unwrap().name, "Button");
    assert_eq!(
        lookup(&catalog, "Buttonn").unwrap_err().suggestions[0].name,
        "Button"
    );
    catalog.components[0].traits.push(TraitDoc {
        name: "Variants".into(),
        path: "Variants".into(),
        methods: vec![MethodDoc {
            name: "primary".into(),
            signature: "fn primary(self) -> Self".into(),
            summary: String::new(),
        }],
    });
    assert_eq!(
        search(&catalog, "primary", 20).unwrap().results[0].name,
        "Button"
    );
    assert!(search(&catalog, " ", 20).is_err());
}
