use super::*;
use clap::Parser;
use menu::{IMAGES, VIDEOS, choice_index};

#[derive(Parser)]
enum Cli {
    Model {
        #[command(subcommand)]
        command: Model,
    },
    Image(Image),
    Video(Video),
}

fn input(args: &[&str]) -> Input {
    let Cli::Model {
        command: Model::Run { input, .. },
    } = Cli::try_parse_from(
        ["rh", "model", "run"]
            .into_iter()
            .chain(args.iter().copied()),
    )
    .unwrap()
    else {
        panic!("expected model run")
    };
    input
}

fn build(def: Value, args: &[&str]) -> Value {
    payload(&def, &input(args), |s| Ok(format!("url:{s}"))).unwrap()
}

#[test]
fn catalog_includes_every_menu_endpoint() {
    let data = catalog().unwrap();
    let items = endpoints(&data);
    assert_eq!(items.len(), 356);
    for (kind, choices) in [("image", IMAGES.as_slice()), ("video", VIDEOS.as_slice())] {
        for c in choices {
            for id in [c.text, c.image] {
                assert_eq!(lookup(items, id).unwrap()["output_type"], kind, "{id}");
            }
        }
    }
}

#[test]
fn list_returns_full_definitions_in_catalog_order() {
    let items = [
        json!({"output_type":"video","task":"t"}),
        json!({"output_type":"image","task":"t","params":[1]}),
        json!({"output_type":"image","task":"other"}),
    ];
    assert_eq!(
        list(&items, None, None),
        json!({"total":3,"endpoints":items})
    );
    assert_eq!(
        list(&items, Some("image"), Some("t")),
        json!({"total":1,"endpoints":[items[1]]})
    );
    assert_eq!(
        list(&items, None, Some("bad")),
        json!({"total":0,"endpoints":[]})
    );
}

#[test]
fn task_rank_is_stable_and_explicit_id_takes_priority() {
    let items = [
        json!({"endpoint":"a","task":"t"}),
        json!({"endpoint":"b","task":"t","popularity":1}),
        json!({"endpoint":"c","task":"t","popularity":1}),
    ];
    assert_eq!(select(&items, None, Some("t")).unwrap(), &items[1]);
    assert_eq!(select(&items, Some("a"), Some("t")).unwrap(), &items[0]);
    assert!(select(&items, Some("missing"), Some("t")).is_err());
    assert!(select(&items, None, Some("missing")).is_err());
    assert!(select(&items, None, None).is_err());
}

#[test]
fn upstream_prompt_coercion_and_required_defaults() {
    let def = json!({"output_type":"image","params":[
        {"key":"prompt","type":"STRING","required":true},
        {"key":"num","type":"INT"}, {"key":"enabled","type":"BOOLEAN"},
        {"key":"aspectRatio","type":"LIST","required":true,"default":"1:1"},
        {"key":"optional","required":false,"default":123}
    ]});
    assert_eq!(
        build(
            def,
            &["-p", "a cat", "--param", "num=2", "--param", "enabled=true"]
        ),
        json!({"prompt":"a cat","num":2,"enabled":true,"aspectRatio":"1:1"})
    );
}

#[test]
fn param_splits_once_preserves_unknown_strings_and_overrides_prompt() {
    let def = json!({"params":[{"key":"text"},{"key":"prompt"}]});
    assert_eq!(
        build(
            def,
            &[
                "-p",
                "first",
                "--param",
                "a=b=c",
                "--param",
                "n=1",
                "--param",
                "text=second",
                "--param",
                "text=last"
            ]
        ),
        json!({"text":"last","a":"b=c","n":"1"})
    );
    assert_eq!(
        build(json!({}), &["-p", "fallback"]),
        json!({"prompt":"fallback"})
    );
    assert!(
        payload(
            &json!({}),
            &input(&["--param", "invalid"]),
            |_| unreachable!()
        )
        .is_err()
    );
}

#[test]
fn numeric_fallback_and_boolean_spellings() {
    for truth in ["true", "1", "YES", "Y", "On"] {
        assert_eq!(coerce(truth, Some("BOOLEAN")), true);
    }
    assert_eq!(coerce("no", Some("BOOLEAN")), false);
    assert_eq!(coerce(" 1.25 ", Some("FLOAT")), json!(1.25));
    assert_eq!(coerce("-42", Some("INT")), json!(-42));
    for kind in ["FLOAT", "INT", "LIST"] {
        assert_eq!(coerce("bad", Some(kind)), "bad");
    }
}

#[test]
fn multiple_image_slot_takes_priority_only_for_multiple_sources() {
    let def = json!({"params":[{"key":"first","type":"IMAGE"},{"key":"refs","type":"IMAGE","multiple":true}]});
    assert_eq!(build(def.clone(), &["-i", "a"]), json!({"first":"url:a"}));
    assert_eq!(
        build(def, &["-i", "a", "--image", "b"]),
        json!({"refs":["url:a","url:b"]})
    );
    assert_eq!(
        build(
            json!({"params":[{"key":"refs","type":"IMAGE","multiple":true}]}),
            &["-i", "a"]
        ),
        json!({"refs":["url:a"]})
    );
}

#[test]
fn scalar_media_slots_zip_and_ignore_excess() {
    let def = json!({"params":[{"key":"start","type":"IMAGE"},{"key":"end","type":"IMAGE"},{"key":"clip","type":"VIDEO"},{"key":"sound","type":"AUDIO"}]});
    assert_eq!(
        build(
            def,
            &[
                "-i", "a", "-i", "b", "-i", "c", "--video", "v", "--audio", "s"
            ]
        ),
        json!({"start":"url:a","end":"url:b","clip":"url:v","sound":"url:s"})
    );
    assert_eq!(
        payload(
            &json!({}),
            &input(&["-i", "a", "--audio", "s"]),
            |_| unreachable!()
        )
        .unwrap(),
        json!({})
    );
}

#[test]
fn menu_numbers_names_aliases_and_fallbacks() {
    for choices in [IMAGES.as_slice(), VIDEOS.as_slice()] {
        for n in 1..=choices.len() {
            assert_eq!(choice_index(choices, &n.to_string()), n - 1);
        }
        for raw in ["", "unknown", " 默认 "] {
            assert_eq!(choice_index(choices, raw), 0);
        }
    }
    assert_eq!(IMAGES[choice_index(&IMAGES, "MJ")].image, IMAGES[0].image);
    assert_eq!(choice_index(&IMAGES, "gpt IMAGE 2"), 3);
    assert_eq!(choice_index(&VIDEOS, " 4K "), 7);
    assert_eq!(choice_index(&VIDEOS, "pro"), 2); // First substring match, even before an exact alias.
}

#[test]
fn shortcut_flags_and_duration_precedence() {
    assert!(Cli::try_parse_from(["rh", "image"]).is_err());
    assert!(Cli::try_parse_from(["rh", "video"]).is_err());
    let Cli::Image(image) = Cli::try_parse_from([
        "rh", "image", "-m", "mj", "-p", "cat", "-i", "a", "-o", "out",
    ])
    .unwrap() else {
        unreachable!()
    };
    drop(image);
    let Cli::Video(video) = Cli::try_parse_from([
        "rh",
        "video",
        "-p",
        "cat",
        "--duration",
        "8",
        "--param",
        "duration=5",
    ])
    .unwrap() else {
        unreachable!()
    };
    let (_, _, options) = video.into_parts();
    assert_eq!(options.param, ["duration=5", "duration=8"]);
}
