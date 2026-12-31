//! What an assistant reads when something is refused: the cause, and what to send instead.
use plugin_kit::rpc::{Fault, Out};
use plugin_kit::serde_json::Value;
use plugin_kit::tools::tell;

fn why(key: &str) -> &'static str {
    match key {
        "error.storage" => "This computer could not store it. Try again.",
        "error.gone" => "There is no charter with this id. Take `id` from charter_parties_find.",
        "error.cancelled" => "The charter is cancelled or withdrawn and takes no more changes. Copy it with charter_parties_edit `copy` to go on with its terms.",
        "error.locked" => "The charter is confirmed, so these terms are locked. Set its status back with charter_parties_edit `status` first, if the user agrees. `locked` of charter_parties_find names the locked fields.",
        "error.number_used" => "This number was given to a charter before. Send another `no`, or leave it out.",
        "error.limit_contracts" => "There is room for 5,000 charters.",
        "error.limit_turns" => "This makes more than 400 installments. Shorten the period or lengthen `cycle`.",
        "error.limit_rows" => "Too many rows. Send fewer.",
        "error.limit_files" => "A charter keeps 30 files and links at most.",
        "error.limit_views" => "30 views can be kept. Delete one with charter_parties_edit_view first.",
        "error.nothing" => "Send the words to read in `text`.",
        "error.notice_text" => "Send days before, such as `20/10/5`, each from 0 to 365.",
        "error.option_order" => "An earlier option is still open. Exercise that one first.",
        "error.option_kept" => "This option is exercised, and a row of hire came from it. Use charter_parties_edit_extension `take_back` first, or change that row of hire.",
        "error.option_later" => "A later option is exercised too. Take that one back first.",
        "error.option_used" => "This option is exercised already.",
        "error.option_over" => "The charter has ended, so its options cannot be exercised.",
        "error.option_paid" => "An installment inside the extended period is handled. Reopen it with charter_parties_edit_hire first.",
        "error.option_start" => "The option has no start or no length. Set `delivery/est` and the period of the charter, or `n` and `unit` of the option.",
        "error.why" => "Send the reason in `why`.",
        "error.name" => "Send a name.",
        "error.address" => "Send an address that begins with https:// in `url`.",
        "error.currency_kept" => "Installments are handled, so the currency stays. Reopen them with charter_parties_edit_hire first.",
        "error.fonts" => "This computer has no font for a PDF in this language. Send another `lang`.",
        "error.status_kind" => "This charter does not take that status. `steps` of charter_parties_find lists those it takes.",
        "error.row_gone" => "There is no such row in this charter. Read the charter again and take the id from there.",
        "error.template_gone" => "There is no such template. Take the id from charter_parties_templates; its kind must be the same.",
        "error.view_gone" => "There is no such view. Take the id from charter_parties_views.",
        "error.task_gone" => "There is no such task. Take the id from charter_parties_tasks.",
        "error.file_gone" => "There is no such file. Take the id from charter_parties_files.",
        "error.turn_gone" => "The terms give no installment with this number. Read charter_parties_hires.",
        "error.turn_there" => "The terms still give this installment. Only one that is gone can be forgotten; use `reopen`.",
        "error.rate_open" => "The rate of this installment is open. Set it with charter_parties_edit at `hire/<row>/rate` first.",
        "error.carried_first" => "The difference of this installment went into a later one. Remove that deduction with `cut_remove` first.",
        "error.carried" => "This amount was carried over from other installments and cannot be edited. Remove it with `cut_remove`, then `carry` again.",
        "error.no_drift" => "No handled installment differs from the terms of today.",
        "error.no_turn" => "Every installment is handled, so there is none to put the difference in.",
        "error.amount" => "Send `amount` as a number other than 0, such as `1250.50`.",
        "error.schedule_long" => "Ask for at most three years, with `from` before `to`.",
        "bad.need_vessel" => "a ship is needed",
        "bad.need_cargo" => "a cargo is needed",
        "bad.need_party" => "a counterparty is needed",
        "bad.time" => "write it as `2027-01-15 06:00`",
        "bad.date" => "write it as `2027-01-15`",
        "bad.year" => "years from 1990 to 2100",
        "bad.number" => "must be a number",
        "bad.range" => "out of range",
        "bad.long" => "too long",
        "bad.order" => "the end is before the start",
        "bad.overlap" => "rows of hire overlap",
        "bad.future" => "an actual time cannot be later than now",
        "bad.need_delivery" => "write the actual delivery first",
        "bad.subjects" => "the charter is still on subjects; set its status to `fixed` first",
        "bad.max_short" => "the most is shorter than the least",
        "bad.start_late" => "the reminder is after the deadline",
        "bad.currency" => "three letters, such as USD",
        "bad.same_days" => "there is a notice for these days already",
        "bad.need_date" => "a deadline is needed: `date`, or `base` with `days`",
        "bad.need_contract" => "a charter is needed in `contract` to count from",
        "bad.need_act" => "write the actual time with charter_parties_edit `change`; the status follows it",
        "bad.clear_act" => "set the actual time to null with charter_parties_edit `change`; the status follows it",
        "bad.zone" => "write a time zone such as Asia/Seoul",
        "bad.too_many_turns" => "this makes more than 400 installments",
        _ => "It did not work. Read the record again, check the arguments and try once more.",
    }
}

/// A refusal of the functions the screen uses, in words an assistant can act on.
pub fn english(f: Fault) -> Fault {
    if f.1.starts_with("error.") {
        tell(why(&f.1))
    } else if f.1.starts_with("bad.") {
        tell(format!("Nothing was saved: {}.", why(&f.1)))
    } else {
        f
    }
}

/// An answer of those functions, or the refusal inside it.
pub fn settled(v: Value) -> Out<Value> {
    if let Some(bad) = v["bad"].as_array().filter(|b| !b.is_empty()) {
        let said: Vec<String> = bad.iter().take(12).map(|b| format!("`{}`: {}", b["at"].as_str().unwrap_or_default(), why(&format!("bad.{}", b["key"].as_str().unwrap_or_default())))).collect();
        return Err(tell(format!("Nothing was saved. {}.", said.join("; "))));
    }
    if let Some(all) = v["conflict"].as_array() {
        let at: Vec<String> = all.iter().map(|x| format!("`{}` is now {}", x["at"].as_str().unwrap_or_default(), x["now"])).collect();
        return Err(tell(format!("Nothing was saved. Somebody changed this, or the row is gone: {}. Read the charter again.", at.join("; "))));
    }
    if v["gone"] == true {
        return Err(tell(why("error.gone")));
    }
    if v["stale"] == true {
        return Err(tell("Nothing was made: the charter changed since the table. Call charter_parties_plan again and send its `v`."));
    }
    if let Some(now) = v["changed"].as_str() {
        return Err(tell(format!("Nothing was marked: the total of this installment is {now} now. Send that as `seen` if it is still right.")));
    }
    Ok(v)
}

#[cfg(test)]
pub fn known(key: &str) -> bool {
    why(key) != why("")
}
