use super::*;

#[test]
fn shows_what_the_screens_say() {
    let app = App::test("ko");
    let empty = call(&app, "glance", json!({}));
    assert_eq!((&empty["items"], &empty["last"], &empty["sum"]["in"]), (&json!(0), &json!([]), &json!(0)));
    call(&app, "sample.load", json!({}));
    let s = call(&app, "state", json!({}));
    let first = s["items"][0]["id"].as_i64().unwrap();
    record(&app, "in", first, json!(5));
    record(&app, "out", first, json!(2));
    let (g, counts) = (call(&app, "glance", json!({})), call(&app, "state", json!({}))["counts"].clone());
    for (n, name) in ["low", "soon"].iter().enumerate() {
        assert_eq!((&g["groups"][n]["name"], &g["groups"][n]["n"]), (&json!(name), &counts[name]));
    }
    // The largest gap first: 12 + 3 of 30.
    assert_eq!((&g["groups"][0]["rows"][0]["id"], &g["groups"][0]["rows"][0]["stock"]), (&json!(first), &json!(15)));
    assert_eq!((&g["sum"]["in"], &g["sum"]["out"], &g["safety"]), (&json!(5), &json!(2), &json!(11)));
    assert_eq!((&g["last"][0]["kind"], &g["last"][0]["total"], &g["last"][1]["total"]), (&json!("out"), &json!(-2), &json!(5)));
    assert!(!g.to_string().contains("골목상점"));
    let rev = call(&app, "rev", json!({}));
    assert_eq!((&rev["rev"], &rev["today"]), (&g["rev"], &g["today"]));
}
