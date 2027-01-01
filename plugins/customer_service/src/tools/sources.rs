//! Reading the data sources again and filling AI properties. What they are is the person's to set in the Data tab.
use super::*;

pub const SOURCE: Edit = Edit {
    name: "edit_customer_service_source",
    about: "Reads the data sources now instead of waiting for their time. Reading goes on in the background: customer_service_setup says how far it is. The user adds, changes and removes them in the Data tab.",
    acts: &[Act::new(
        "sync_sources",
        "Reads the data sources again, or the one in `id`.",
        &[],
        &["id"],
    )
    .covers(&["data.refresh_source"])],
    props: || json!({ "id": text("Data source id or name from customer_service_sources") }),
    plan: |hub, _, args, _| {
        let id = match str_of(args, "id") {
            "" => Value::Null,
            key => {
                let all = ask(hub, "data", "sources", json!({}))?;
                pick(list_of(&all, "sources"), key, "data source")?["id"].clone()
            }
        };
        Plan::now(move |hub| {
            let v = ask(hub, "data", "refresh_source", json!({ "id": id }))?;
            begun(json!({ "started": v["started"] }))
        })
    },
};

pub const AI_PROPERTY: Edit = Edit {
    name: "edit_customer_service_ai_property",
    about: "Fills AI properties: what a model says about each record of an object, such as a category. The values are in customer_service_records. The user defines them and says whether a value is right in the Data tab.",
    acts: &[Act::new(
        "run_ai_property",
        "Fills an AI property for the records without a value.",
        &["id"],
        &[],
    )
    .covers(&["data.run_ai_property"])],
    props: || json!({ "id": text("AI property id or name from customer_service_setup") }),
    plan: |hub, _, args, _| {
        let all = ask(hub, "data", "ai_properties", json!({}))?;
        let p = pick(
            list_of(&all, "ai_properties"),
            str_of(args, "id"),
            "AI property",
        )?;
        let id = json!({ "id": p["id"] });
        Plan::now(move |hub| begun(ask(hub, "data", "run_ai_property", id)?))
    },
};
